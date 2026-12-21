// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Command execution inside guest
//!
//! This implementation uses chroot to execute commands inside the
//! mounted guest filesystem.
//!
//! **Requires**: Mounted filesystem and sudo/root permissions

use crate::core::{Error, Result};
use crate::guestfs::Guestfs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

impl Guestfs {
    /// Execute a command in the guest
    ///
    ///
    /// # Arguments
    ///
    /// * `arguments` - Command and arguments as array
    ///
    /// # Returns
    ///
    /// Command output as string
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use guestkit::guestfs::Guestfs;
    ///
    /// let mut g = Guestfs::new().unwrap();
    /// g.add_drive_ro("/path/to/disk.qcow2").unwrap();
    /// g.launch().unwrap();
    ///
    /// // Mount root filesystem first
    /// g.mount_ro("/dev/sda1", "/").unwrap();
    ///
    /// // Execute command
    /// let output = g.command(&["/bin/ls", "/etc"]).unwrap();
    /// println!("Output: {}", output);
    /// ```
    pub fn command(&mut self, arguments: &[&str]) -> Result<String> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: command {:?}", arguments);
        }

        if arguments.is_empty() {
            return Err(Error::InvalidFormat("No command provided".to_string()));
        }

        // Get root mount point (use centralized helper)
        let root_mountpoint = self.find_root_mountpoint()?;

        run_chroot(root_mountpoint, arguments, "")
    }

    /// Execute a command and return output as lines
    ///
    pub fn command_lines(&mut self, arguments: &[&str]) -> Result<Vec<String>> {
        let output = self.command(arguments)?;
        Ok(output.lines().map(|s| s.to_string()).collect())
    }

    /// Execute a shell command inside the guest via chroot
    ///
    /// # Security
    ///
    /// The `command` string is passed directly to `/bin/sh -c` inside the
    /// chroot. Callers must ensure the command string does not contain
    /// unsanitized user input to prevent shell injection. For programmatic
    /// use, prefer `command()` with explicit argument arrays.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use guestkit::guestfs::Guestfs;
    ///
    /// let mut g = Guestfs::new().unwrap();
    /// // ... setup ...
    ///
    /// let output = g.sh("cat /etc/hostname").unwrap();
    /// ```
    pub fn sh(&mut self, command: &str) -> Result<String> {
        // Reject commands with null bytes
        if command.contains('\0') {
            return Err(Error::InvalidFormat(
                "Shell command must not contain null bytes".to_string(),
            ));
        }

        // Reject commands with dangerous shell metacharacters.
        // Callers should use command() with explicit arg arrays for any input
        // that could contain user-controlled data.
        const DANGEROUS_PATTERNS: &[&str] =
            &["$(", "`", "&&", "||", ">>", "<<", "|", ";", ">", "\n", "\r"];
        for pattern in DANGEROUS_PATTERNS {
            if command.contains(pattern) {
                return Err(Error::SecurityViolation(format!(
                    "sh() command contains dangerous shell metacharacter '{}'. \
                     Use command() with explicit args for untrusted input.",
                    pattern.escape_default()
                )));
            }
        }

        self.command(&["/bin/sh", "-c", command])
    }

    /// Execute a shell command containing operators (||, &&, |, >, etc.)
    /// that would be rejected by sh().
    ///
    /// # Safety contract
    /// The command string MUST be a hardcoded developer-controlled literal,
    /// never constructed from user input. Use command() with explicit arg
    /// arrays for any user-controlled data.
    pub fn sh_raw(&mut self, command: &str) -> Result<String> {
        if command.contains('\0') {
            return Err(Error::InvalidFormat(
                "Shell command must not contain null bytes".to_string(),
            ));
        }
        self.command(&["/bin/sh", "-c", command])
    }

    /// Execute a shell command and return output as lines
    ///
    pub fn sh_lines(&mut self, command: &str) -> Result<Vec<String>> {
        let output = self.sh(command)?;
        Ok(output.lines().map(|s| s.to_string()).collect())
    }

    /// Same as [`command`] — quiet variant for call-site compatibility.
    pub fn command_quiet(&mut self, arguments: &[&str]) -> Result<String> {
        self.command(arguments)
    }

    /// Execute a command in the guest chroot with host `/dev`, `/proc` and
    /// `/sys` bind-mounted into the guest root for the duration of the call.
    ///
    /// Tools such as `update-grub`, `grub-mkconfig`, `dracut` and
    /// `update-initramfs` need these (`grub-probe: error: cannot find a device
    /// for / (is /dev mounted?)` otherwise). The binds are always removed
    /// afterwards, also when the command fails or panics.
    ///
    /// A bind that cannot be set up (for example the guest `/dev` is a symlink)
    /// is skipped with a warning; the list of bound and skipped paths is added
    /// to the error message when the command fails. Requires root.
    pub fn command_with_mounts(&mut self, arguments: &[&str]) -> Result<String> {
        self.ensure_ready()?;
        if self.verbose {
            eprintln!("guestfs: command_with_mounts {:?}", arguments);
        }
        if arguments.is_empty() {
            return Err(Error::InvalidFormat("No command provided".to_string()));
        }
        let root = PathBuf::from(self.find_root_mountpoint()?);
        // The root must be one of the directories this handle mounted.
        if !self.mounted.values().any(|mp| Path::new(mp) == root) {
            return Err(Error::SecurityViolation(format!(
                "refusing to bind-mount into {}: not a guest mount point of this handle",
                root.display()
            )));
        }
        run_with_binds(&SystemMountOps, &root, arguments)
    }
}

/// Host paths bound into the guest root, as (host source, path relative to root).
const BIND_TARGETS: &[(&str, &str)] = &[("/dev", "dev"), ("/proc", "proc"), ("/sys", "sys")];

/// Mount primitives, abstracted so the guard logic can be tested without root.
pub(crate) trait MountOps {
    /// Recursive bind of `src` onto `dst`, then made a slave (`MS_SLAVE|MS_REC`)
    /// so unmounting never propagates back to the host.
    fn bind(&self, src: &Path, dst: &Path) -> io::Result<()>;
    /// Unmount `dst`; `lazy` uses `MNT_DETACH`.
    fn umount(&self, dst: &Path, lazy: bool) -> io::Result<()>;
}

pub(crate) struct SystemMountOps;

#[cfg(target_os = "linux")]
impl MountOps for SystemMountOps {
    fn bind(&self, src: &Path, dst: &Path) -> io::Result<()> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| {
            CString::new(p.as_os_str().as_bytes())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))
        };
        let (s, d) = (c(src)?, c(dst)?);
        // SAFETY: valid NUL-terminated strings; null fstype/data are allowed.
        let rc = unsafe {
            libc::mount(
                s.as_ptr(),
                d.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND | libc::MS_REC,
                std::ptr::null(),
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: as above.
        let rc = unsafe {
            libc::mount(
                std::ptr::null(),
                d.as_ptr(),
                std::ptr::null(),
                libc::MS_SLAVE | libc::MS_REC,
                std::ptr::null(),
            )
        };
        if rc != 0 {
            let err = io::Error::last_os_error();
            // Do not leave a possibly shared bind behind.
            unsafe { libc::umount2(d.as_ptr(), libc::MNT_DETACH) };
            return Err(err);
        }
        Ok(())
    }

    fn umount(&self, dst: &Path, lazy: bool) -> io::Result<()> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let d = CString::new(dst.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))?;
        let flags = if lazy { libc::MNT_DETACH } else { 0 };
        // SAFETY: valid NUL-terminated string.
        if unsafe { libc::umount2(d.as_ptr(), flags) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
impl MountOps for SystemMountOps {
    fn bind(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "bind mounts need Linux",
        ))
    }
    fn umount(&self, _: &Path, _: bool) -> io::Result<()> {
        Ok(())
    }
}

/// Prepare `root/<rel>` as a mount point without following symlinks out of the
/// root. The directory is created (one level, non-recursive) if missing; a
/// symlink or non-directory is refused.
fn prepare_mountpoint(root: &Path, rel: &str) -> io::Result<PathBuf> {
    let target = root.join(rel);
    match std::fs::symlink_metadata(&target) {
        Ok(md) if md.file_type().is_symlink() => Err(io::Error::other(format!(
            "{} is a symlink, not following it",
            target.display()
        ))),
        Ok(md) if md.is_dir() => Ok(target),
        Ok(_) => Err(io::Error::other(format!(
            "{} is not a directory",
            target.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir(&target)?;
            Ok(target)
        }
        Err(e) => Err(e),
    }
}

/// Binds that are removed again when dropped (reverse order, lazy fallback).
pub(crate) struct BindGuard<'a, O: MountOps> {
    ops: &'a O,
    bound: Vec<PathBuf>,
    pub(crate) skipped: Vec<String>,
}

impl<'a, O: MountOps> BindGuard<'a, O> {
    pub(crate) fn setup(ops: &'a O, root: &Path) -> Result<Self> {
        if !root.is_absolute() || root.parent().is_none() {
            return Err(Error::SecurityViolation(format!(
                "refusing to bind-mount into {:?}",
                root
            )));
        }
        let mut g = BindGuard {
            ops,
            bound: Vec::new(),
            skipped: Vec::new(),
        };
        for (src, rel) in BIND_TARGETS {
            match prepare_mountpoint(root, rel) {
                Err(e) => g.skip(src, &e),
                Ok(dst) => match ops.bind(Path::new(src), &dst) {
                    Ok(()) => g.bound.push(dst),
                    Err(e) => g.skip(src, &e),
                },
            }
        }
        Ok(g)
    }

    fn skip(&mut self, src: &str, e: &io::Error) {
        eprintln!("guestfs: command_with_mounts: not binding {}: {}", src, e);
        self.skipped.push(format!("{} ({})", src, e));
    }

    #[cfg(test)]
    pub(crate) fn bound(&self) -> &[PathBuf] {
        &self.bound
    }

    fn context(&self) -> String {
        let b: Vec<String> = self.bound.iter().map(|p| p.display().to_string()).collect();
        format!(
            "bound: [{}]; skipped: [{}]",
            b.join(", "),
            self.skipped.join(", ")
        )
    }
}

impl<O: MountOps> Drop for BindGuard<'_, O> {
    fn drop(&mut self) {
        // Reverse order. Only unmounts; nothing under a bound path is removed.
        while let Some(dst) = self.bound.pop() {
            if self.ops.umount(&dst, false).is_err() {
                if let Err(e) = self.ops.umount(&dst, true) {
                    eprintln!(
                        "guestfs: command_with_mounts: failed to unmount {}: {} (mount may be left behind)",
                        dst.display(),
                        e
                    );
                }
            }
        }
    }
}

pub(crate) fn run_with_binds<O: MountOps>(
    ops: &O,
    root: &Path,
    arguments: &[&str],
) -> Result<String> {
    let guard = BindGuard::setup(ops, root)?;
    let ctx = guard.context();
    run_chroot(&root.to_string_lossy(), arguments, &ctx)
    // guard dropped here, after the command has finished
}

fn run_chroot(root: &str, arguments: &[&str], ctx: &str) -> Result<String> {
    let suffix = if ctx.is_empty() {
        String::new()
    } else {
        format!(" ({})", ctx)
    };
    let output = Command::new("chroot")
        .arg(root)
        .args(arguments)
        .output()
        .map_err(|e| {
            Error::CommandFailed(format!(
                "Failed to execute command via chroot: {}. Requires sudo/root.{}",
                e, suffix
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::CommandFailed(format!(
            "Command failed with exit code {:?}: {}{}",
            output.status.code(),
            stderr,
            suffix
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_api_exists() {
        let g = Guestfs::new().unwrap();
        // API structure test - will fail without implementation
        let _ = g;
    }

    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeOps {
        log: RefCell<Vec<String>>,
        fail_bind: Vec<&'static str>,
        fail_plain_umount: bool,
    }

    impl MountOps for FakeOps {
        fn bind(&self, src: &Path, dst: &Path) -> io::Result<()> {
            self.log
                .borrow_mut()
                .push(format!("bind {} {}", src.display(), dst.display()));
            if self.fail_bind.iter().any(|f| Path::new(f) == src) {
                return Err(io::Error::other("denied"));
            }
            Ok(())
        }
        fn umount(&self, dst: &Path, lazy: bool) -> io::Result<()> {
            self.log.borrow_mut().push(format!(
                "umount{} {}",
                if lazy { "-l" } else { "" },
                dst.display()
            ));
            if !lazy && self.fail_plain_umount {
                return Err(io::Error::other("busy"));
            }
            Ok(())
        }
    }

    fn tmp_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gk-bind-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rel(ops: &FakeOps, root: &Path) -> Vec<String> {
        let r = format!("{}/", root.display());
        ops.log.borrow().iter().map(|l| l.replace(&r, "")).collect()
    }

    #[test]
    fn binds_then_unbinds_in_reverse() {
        let root = tmp_root("seq");
        let ops = FakeOps::default();
        {
            let g = BindGuard::setup(&ops, &root).unwrap();
            assert_eq!(g.bound().len(), 3);
            assert!(root.join("proc").is_dir());
        }
        assert_eq!(
            rel(&ops, &root),
            [
                "bind /dev dev",
                "bind /proc proc",
                "bind /sys sys",
                "umount sys",
                "umount proc",
                "umount dev"
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_runs_on_panic() {
        let root = tmp_root("panic");
        let ops = FakeOps::default();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = BindGuard::setup(&ops, &root).unwrap();
            panic!("boom");
        }));
        assert!(r.is_err());
        assert_eq!(
            ops.log
                .borrow()
                .iter()
                .filter(|l| l.starts_with("umount"))
                .count(),
            3
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_bind_is_skipped_and_only_bound_are_unmounted() {
        let root = tmp_root("skip");
        let ops = FakeOps {
            fail_bind: vec!["/proc"],
            ..Default::default()
        };
        {
            let g = BindGuard::setup(&ops, &root).unwrap();
            assert_eq!(g.bound().len(), 2);
            assert_eq!(g.skipped.len(), 1);
            assert!(g.context().contains("skipped: [/proc"));
        }
        let log = rel(&ops, &root);
        assert!(log.contains(&"umount dev".to_string()));
        assert!(log.contains(&"umount sys".to_string()));
        assert!(!log.contains(&"umount proc".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lazy_fallback_when_plain_umount_fails() {
        let root = tmp_root("lazy");
        let ops = FakeOps {
            fail_plain_umount: true,
            ..Default::default()
        };
        drop(BindGuard::setup(&ops, &root).unwrap());
        let n = ops
            .log
            .borrow()
            .iter()
            .filter(|l| l.starts_with("umount-l"))
            .count();
        assert_eq!(n, 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_mountpoint_is_not_followed() {
        let root = tmp_root("symlink");
        let outside = tmp_root("symlink-outside");
        std::os::unix::fs::symlink(&outside, root.join("dev")).unwrap();
        let ops = FakeOps::default();
        {
            let g = BindGuard::setup(&ops, &root).unwrap();
            assert_eq!(g.bound().len(), 2);
            assert!(g.skipped[0].starts_with("/dev"));
        }
        assert!(!rel(&ops, &root).iter().any(|l| l.contains("dev")));
        // nothing was created inside the symlink target
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn refuses_bad_roots() {
        let ops = FakeOps::default();
        assert!(BindGuard::setup(&ops, Path::new("/")).is_err());
        assert!(BindGuard::setup(&ops, Path::new("relative/dir")).is_err());
        assert!(ops.log.borrow().is_empty());
    }

    #[test]
    fn command_failure_is_unwound_and_reports_context() {
        let root = tmp_root("fail");
        let ops = FakeOps::default();
        // chroot fails (not root / no such binary); either way guard must unwind.
        let r = run_with_binds(&ops, &root, &["/nonexistent-cmd"]);
        assert!(r.is_err());
        assert!(r.unwrap_err().to_string().contains("bound: ["));
        assert_eq!(
            ops.log
                .borrow()
                .iter()
                .filter(|l| l.starts_with("umount"))
                .count(),
            3
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Needs root and Linux: binds the real host dirs into a scratch root.
    #[test]
    #[ignore]
    fn real_bind_roundtrip_leaves_no_mounts() {
        let root = tmp_root("real");
        {
            let g = BindGuard::setup(&SystemMountOps, &root).unwrap();
            assert_eq!(g.bound().len(), 3);
        }
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap();
        assert!(!mounts.contains(root.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
