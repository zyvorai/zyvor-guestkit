// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! File operations for disk image manipulation
//!
//! This implementation uses mounted filesystems (via NBD) to perform
//! file operations using standard Rust file I/O.

use crate::core::{Error, Result};
use crate::guestfs::security_utils::PathValidator;
use crate::guestfs::Guestfs;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

impl Guestfs {
    /// Find the host path where guest `/` is mounted.
    ///
    /// Prefer the shortest recorded host mountpoint: guest `/` is mounted at
    /// `mount_root` itself, while `/boot`, `/boot/efi`, etc. are longer paths
    /// under it. Do **not** prefer well-known names like `/dev/sda1` —
    /// Rocky/RHEL GenericCloud often puts root on `/dev/sda4` and EFI on
    /// `/dev/sda2`; treating sda2 as root made uploads resolve under the
    /// EFI vfat mount (`…/boot/efi/etc/…`) and fail with ENOENT.
    pub(crate) fn find_root_mountpoint(&self) -> Result<&str> {
        if let Some(root) = &self.mount_root {
            let root_s = root.to_string_lossy();
            if let Some(mp) = self
                .mounted
                .values()
                .find(|mp| mp.as_str() == root_s.as_ref())
            {
                return Ok(mp.as_str());
            }
        }

        self.mounted
            .values()
            .min_by_key(|mp| mp.len())
            .ok_or_else(|| {
                Error::InvalidState("No filesystem mounted. Call mount_ro() first.".to_string())
            })
            .map(|s| s.as_str())
    }

    /// Host directory where the guest `/` is mounted (read-only inspection
    /// helpers walk the tree from here; callers must confine symlinks, see
    /// `offline::GuestRoot`).
    pub fn guest_root_dir(&self) -> Result<PathBuf> {
        Ok(PathBuf::from(self.find_root_mountpoint()?))
    }

    /// Resolve guest path to host path (internal helper)
    ///
    /// This function securely resolves guest paths by:
    /// 1. Validating the path doesn't contain dangerous patterns like ".."
    /// 2. Normalizing the path
    /// 3. Canonicalizing it to resolve symlinks
    /// 4. Verifying the canonical path stays within the guest root
    pub(crate) fn resolve_guest_path(&self, guest_path: &str) -> Result<PathBuf> {
        // 1. Validate path to prevent path traversal attacks
        PathValidator::validate_fs_path(guest_path)?;

        // 2. Find root mount
        let root_mountpoint = self.find_root_mountpoint()?;

        // 3. Resolve inside the guest root. Symlinks are followed relative to the
        // guest's "/", never the host's: an absolute guest symlink such as
        // /etc/mtab -> /proc/self/mounts must not be re-evaluated against the host
        // (it either failed spuriously, or, for a dangling link, let write()
        // escape to a host path).
        let root_canonical = PathBuf::from(root_mountpoint).canonicalize().map_err(|e| {
            Error::InvalidState(format!("Failed to canonicalize mount root: {}", e))
        })?;
        resolve_in_root(&root_canonical, guest_path)
    }

    /// Like [`Self::resolve_guest_path`], but the last component is not
    /// followed. Operations on a link itself (`rm`, `ln_s`, `readlink`,
    /// `is_symlink`, ...) must use this, or they act on the link's target.
    pub(crate) fn resolve_guest_path_nofollow(&self, guest_path: &str) -> Result<PathBuf> {
        PathValidator::validate_fs_path(guest_path)?;
        let root_canonical = PathBuf::from(self.find_root_mountpoint()?)
            .canonicalize()
            .map_err(|e| {
                Error::InvalidState(format!("Failed to canonicalize mount root: {}", e))
            })?;
        resolve_in_root_nofollow(&root_canonical, guest_path)
    }

    /// Check if path is a file
    ///
    pub fn is_file(&mut self, path: &str) -> Result<bool> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: is_file {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        Ok(host_path.is_file())
    }

    /// Check if path is a directory
    ///
    pub fn is_dir(&mut self, path: &str) -> Result<bool> {
        self.ensure_ready()?;

        if self.trace {
            eprintln!("guestfs: is_dir {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        Ok(host_path.is_dir())
    }

    /// Check if path exists
    ///
    pub fn exists(&mut self, path: &str) -> Result<bool> {
        self.ensure_ready()?;

        if self.trace {
            eprintln!("guestfs: exists {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        if host_path.exists() {
            return Ok(true);
        }
        // The host's view can disagree with the guest's: an absolute symlink such as
        // Alpine's /bin/sh -> /bin/busybox points at the *host's* /bin/busybox when
        // followed natively. Re-resolve it with the guest root as "/".
        let root = self.find_root_mountpoint()?;
        Ok(guest_path_exists(Path::new(root), path))
    }

    /// Read file content as bytes
    ///
    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>> {
        self.ensure_ready()?;

        // Only show detailed file operations in trace mode (not verbose)
        if self.trace {
            eprintln!("guestfs: read_file {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        read_regular_file(&host_path, MAX_READ_FILE_SIZE)
            .map_err(|e| Error::NotFound(format!("Failed to read {}: {}", path, e)))
    }

    /// Read file as text
    ///
    pub fn cat(&mut self, path: &str) -> Result<String> {
        let bytes = self.read_file(path)?;
        String::from_utf8(bytes).map_err(|e| Error::InvalidFormat(format!("Not UTF-8: {}", e)))
    }

    /// Read file as lines
    ///
    pub fn read_lines(&mut self, path: &str) -> Result<Vec<String>> {
        let content = self.cat(path)?;
        Ok(content.lines().map(|s| s.to_string()).collect())
    }

    /// Write content to file
    ///
    pub fn write(&mut self, path: &str, content: &[u8]) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot write to file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: write {} ({} bytes)", path, content.len());
        }

        let host_path = self.resolve_guest_path(path)?;
        fs::write(&host_path, content)
            .map_err(|e| Error::CommandFailed(format!("Failed to write {}: {}", path, e)))
    }

    /// Create directory
    ///
    pub fn mkdir(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot create directory on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: mkdir {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        fs::create_dir(&host_path).map_err(|e| {
            Error::CommandFailed(format!("Failed to create directory {}: {}", path, e))
        })
    }

    /// Create directory with parents
    ///
    pub fn mkdir_p(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot create directory on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: mkdir_p {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        fs::create_dir_all(&host_path).map_err(|e| {
            Error::CommandFailed(format!("Failed to create directory {}: {}", path, e))
        })
    }

    /// List directory contents
    ///
    pub fn ls(&mut self, directory: &str) -> Result<Vec<String>> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: ls {}", directory);
        }

        let host_path = self.resolve_guest_path(directory)?;
        let entries = fs::read_dir(&host_path).map_err(|e| {
            Error::NotFound(format!("Failed to read directory {}: {}", directory, e))
        })?;

        let mut names = Vec::new();
        for entry in entries {
            match entry {
                Ok(e) => names.push(e.file_name().to_string_lossy().to_string()),
                Err(e) => log::debug!("Skipping unreadable directory entry: {}", e),
            }
        }

        names.sort();
        Ok(names)
    }

    /// List directory with long format
    ///
    pub fn ll(&mut self, directory: &str) -> Result<String> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: ll {}", directory);
        }

        let host_path = self.resolve_guest_path(directory)?;

        // Use ls -l command for long listing
        let output = std::process::Command::new("ls")
            .arg("-l")
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute ls: {}", e)))?;

        if !output.status.success() {
            return Err(Error::NotFound(format!(
                "Directory listing failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Get file size
    ///
    pub fn filesize(&mut self, file: &str) -> Result<i64> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: filesize {}", file);
        }

        let host_path = self.resolve_guest_path(file)?;
        let metadata = fs::metadata(&host_path)
            .map_err(|e| Error::NotFound(format!("Failed to get size of {}: {}", file, e)))?;

        let len = metadata.len();
        i64::try_from(len)
            .map_err(|_| Error::InvalidOperation(format!("File size {} exceeds i64::MAX", len)))
    }

    /// Remove directory
    ///
    pub fn rmdir(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot remove directory on read-only filesystem".to_string(),
            ));
        }

        if self.trace {
            eprintln!("guestfs: rmdir {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;
        fs::remove_dir(&host_path).map_err(|e| {
            Error::CommandFailed(format!("Failed to remove directory {}: {}", path, e))
        })
    }

    /// Touch a file (create empty or update timestamp)
    ///
    pub fn touch(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot touch file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: touch {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Create file if it doesn't exist
        if !host_path.exists() {
            fs::File::create(&host_path)
                .map_err(|e| Error::CommandFailed(format!("Failed to touch {}: {}", path, e)))?;
        } else {
            // Update mtime to current time
            let file = fs::OpenOptions::new()
                .write(true)
                .open(&host_path)
                .map_err(|e| Error::CommandFailed(format!("Failed to touch {}: {}", path, e)))?;
            file.set_modified(std::time::SystemTime::now())
                .map_err(|e| {
                    Error::CommandFailed(format!("Failed to update mtime for {}: {}", path, e))
                })?;
        }

        Ok(())
    }

    /// Change file permissions
    ///
    pub fn chmod(&mut self, mode: i32, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot chmod on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: chmod {:o} {}", mode, path);
        }

        let host_path = self.resolve_guest_path(path)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = fs::Permissions::from_mode(mode as u32);
            fs::set_permissions(&host_path, permissions)
                .map_err(|e| Error::CommandFailed(format!("Failed to chmod {}: {}", path, e)))
        }

        #[cfg(not(unix))]
        {
            Err(Error::Unsupported(
                "Chmod is only supported on Unix systems".to_string(),
            ))
        }
    }

    /// Change file ownership
    ///
    pub fn chown(&mut self, owner: i32, group: i32, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot chown on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: chown {}:{} {}", owner, group, path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Use chown command to change ownership
        let output = std::process::Command::new("chown")
            .arg(format!("{}:{}", owner, group))
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute chown: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Chown failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(())
    }

    /// Resolve symlink to real path
    ///
    pub fn realpath(&mut self, path: &str) -> Result<String> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: realpath {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Canonicalize to resolve symlinks and relative paths
        let canonical = fs::canonicalize(&host_path)
            .map_err(|e| Error::NotFound(format!("Failed to resolve path {}: {}", path, e)))?;

        // Convert back to guest path by stripping the mount root prefix
        let root_mountpoint = self.find_root_mountpoint()?;

        let canonical_str = canonical.to_string_lossy();
        let guest_path = canonical_str
            .strip_prefix(root_mountpoint)
            .unwrap_or(&canonical_str);

        // Ensure path starts with /
        let result = if guest_path.starts_with('/') {
            guest_path.to_string()
        } else {
            format!("/{}", guest_path)
        };

        Ok(result)
    }

    /// Copy file
    ///
    pub fn cp(&mut self, src: &str, dest: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot copy file on read-only filesystem".to_string(),
            ));
        }

        if self.trace {
            eprintln!("guestfs: cp {} {}", src, dest);
        }

        let src_path = self.resolve_guest_path(src)?;
        let dest_path = self.resolve_guest_path(dest)?;

        fs::copy(&src_path, &dest_path).map_err(|e| {
            Error::CommandFailed(format!("Failed to copy {} to {}: {}", src, dest, e))
        })?;

        Ok(())
    }

    /// Copy file preserving attributes
    ///
    pub fn cp_a(&mut self, src: &str, dest: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot copy file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: cp_a {} {}", src, dest);
        }

        let src_path = self.resolve_guest_path(src)?;
        let dest_path = self.resolve_guest_path(dest)?;

        // Use cp command to preserve attributes
        let output = std::process::Command::new("cp")
            .arg("-a")
            .arg(&src_path)
            .arg(&dest_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute cp: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Failed to copy {} to {}: {}",
                src,
                dest,
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(())
    }

    /// Copy recursively
    ///
    pub fn cp_r(&mut self, src: &str, dest: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot copy file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: cp_r {} {}", src, dest);
        }

        let src_path = self.resolve_guest_path(src)?;
        let dest_path = self.resolve_guest_path(dest)?;

        // Use cp command for recursive copy
        let output = std::process::Command::new("cp")
            .arg("-r")
            .arg(&src_path)
            .arg(&dest_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute cp: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Failed to copy {} to {}: {}",
                src,
                dest,
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(())
    }

    /// Move/rename file
    ///
    pub fn mv(&mut self, src: &str, dest: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot move file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: mv {} {}", src, dest);
        }

        let src_path = self.resolve_guest_path_nofollow(src)?;
        let mut dest_path = self.resolve_guest_path(dest)?;
        if !dest_path.is_dir() {
            // Replace a destination link itself, not what it points at.
            dest_path = self.resolve_guest_path_nofollow(dest)?;
        }

        fs::rename(&src_path, &dest_path)
            .map_err(|e| Error::CommandFailed(format!("Failed to move {} to {}: {}", src, dest, e)))
    }

    /// Download file from guest to host
    ///
    pub fn download(&mut self, remotefilename: &str, filename: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: download {} {}", remotefilename, filename);
        }

        let guest_path = self.resolve_guest_path(remotefilename)?;
        let host_path = Path::new(filename);

        fs::copy(&guest_path, host_path).map_err(|e| {
            Error::CommandFailed(format!(
                "Failed to download {} to {}: {}",
                remotefilename, filename, e
            ))
        })?;

        Ok(())
    }

    /// Upload file from host to guest
    ///
    pub fn upload(&mut self, filename: &str, remotefilename: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: upload {} {}", filename, remotefilename);
        }

        let host_path = Path::new(filename);
        let guest_path = self.resolve_guest_path(remotefilename)?;

        fs::copy(host_path, &guest_path).map_err(|e| {
            Error::CommandFailed(format!(
                "Failed to upload {} to {}: {}",
                filename, remotefilename, e
            ))
        })?;

        Ok(())
    }

    /// Append content to file
    ///
    pub fn write_append(&mut self, path: &str, content: &[u8]) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot write_append: filesystem is read-only".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: write_append {} ({} bytes)", path, content.len());
        }

        let host_path = self.resolve_guest_path(path)?;

        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&host_path)
            .map_err(|e| {
                Error::CommandFailed(format!("Failed to open {} for append: {}", path, e))
            })?;

        file.write_all(content)
            .map_err(|e| Error::CommandFailed(format!("Failed to append to {}: {}", path, e)))?;

        Ok(())
    }

    /// Search file for pattern
    ///
    pub fn grep(&mut self, regex: &str, path: &str) -> Result<Vec<String>> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: grep {} {}", regex, path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Use grep command
        let output = std::process::Command::new("grep")
            .arg("-e")
            .arg(regex)
            .arg("--")
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute grep: {}", e)))?;

        // grep returns exit code 1 if no matches found, which is not an error
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    /// Search file for pattern (extended regex)
    ///
    pub fn egrep(&mut self, regex: &str, path: &str) -> Result<Vec<String>> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: egrep {} {}", regex, path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Use grep with -E flag for extended regex
        let output = std::process::Command::new("grep")
            .arg("-E")
            .arg("-e")
            .arg(regex)
            .arg("--")
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute egrep: {}", e)))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    /// Search file for fixed strings
    ///
    pub fn fgrep(&mut self, pattern: &str, path: &str) -> Result<Vec<String>> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: fgrep {} {}", pattern, path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Use grep with -F flag for fixed string matching
        let output = std::process::Command::new("grep")
            .arg("-F")
            .arg("-e")
            .arg(pattern)
            .arg("--")
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute fgrep: {}", e)))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    /// Find files
    ///
    pub fn find(&mut self, directory: &str) -> Result<Vec<String>> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: find {}", directory);
        }

        let host_path = self.resolve_guest_path(directory)?;

        // Use find command
        let output = std::process::Command::new("find")
            .arg(&host_path)
            .arg("-type")
            .arg("f")
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute find: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Find failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        // Remove the host mount prefix to return guest paths
        let prefix = host_path.to_string_lossy();
        Ok(stdout
            .lines()
            .map(|line| {
                line.strip_prefix(prefix.as_ref())
                    .unwrap_or(line)
                    .to_string()
            })
            .collect())
    }

    /// Find files (NUL-separated)
    ///
    pub fn find0(&mut self, directory: &str, files: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: find0 {} {}", directory, files);
        }

        // Validate output path: must not contain ".." and must be an absolute path
        if files.contains("..") {
            return Err(Error::SecurityViolation(
                "Output path must not contain '..'".to_string(),
            ));
        }
        let files_path = Path::new(files);
        if !files_path.is_absolute() {
            return Err(Error::InvalidFormat(
                "Output path must be absolute".to_string(),
            ));
        }

        let host_path = self.resolve_guest_path(directory)?;

        // Use find command with -print0 to get NUL-separated output
        let output = std::process::Command::new("find")
            .arg(&host_path)
            .arg("-type")
            .arg("f")
            .arg("-print0")
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute find: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Find failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        // Write output to the specified file
        fs::write(files, &output.stdout).map_err(|e| {
            Error::CommandFailed(format!("Failed to write find0 output to {}: {}", files, e))
        })
    }

    /// Calculate disk usage
    ///
    pub fn du(&mut self, path: &str) -> Result<i64> {
        self.ensure_ready()?;

        if self.verbose {
            eprintln!("guestfs: du {}", path);
        }

        let host_path = self.resolve_guest_path(path)?;

        // Use du command to get disk usage in bytes
        let output = std::process::Command::new("du")
            .arg("-sb")
            .arg(&host_path)
            .output()
            .map_err(|e| Error::CommandFailed(format!("Failed to execute du: {}", e)))?;

        if !output.status.success() {
            return Err(Error::CommandFailed(format!(
                "Du failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        // Parse output: "12345\t/path"
        let size_str = stdout
            .split_whitespace()
            .next()
            .ok_or_else(|| Error::InvalidFormat("Invalid du output".to_string()))?;

        size_str
            .parse::<i64>()
            .map_err(|e| Error::InvalidFormat(format!("Failed to parse du output: {}", e)))
    }

    /// Remove a file
    ///
    pub fn rm(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot remove file on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: rm {}", path);
        }

        let host_path = self.resolve_guest_path_nofollow(path)?;

        let Ok(meta) = fs::symlink_metadata(&host_path) else {
            return Err(Error::NotFound(format!("File not found: {}", path)));
        };

        if meta.is_dir() {
            return Err(Error::InvalidOperation(format!(
                "Cannot rm directory (use rmdir or rm_rf): {}",
                path
            )));
        }

        fs::remove_file(&host_path).map_err(Error::Io)
    }

    /// Remove a file, but don't error if it doesn't already exist
    /// (equivalent to shell `rm -f`).
    pub fn rm_f(&mut self, path: &str) -> Result<()> {
        match self.rm(path) {
            Ok(()) => Ok(()),
            Err(Error::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Rename (move) a file or directory within the guest filesystem
    /// (libguestfs-compatible name for the existing `mv`).
    pub fn rename(&mut self, src: &str, dst: &str) -> Result<()> {
        self.mv(src, dst)
    }

    /// Remove a file or directory recursively (force)
    ///
    pub fn rm_rf(&mut self, path: &str) -> Result<()> {
        self.ensure_ready()?;

        if self.readonly {
            return Err(Error::PermissionDenied(
                "Cannot remove on read-only filesystem".to_string(),
            ));
        }

        if self.verbose {
            eprintln!("guestfs: rm_rf {}", path);
        }

        let host_path = self.resolve_guest_path_nofollow(path)?;

        let Ok(meta) = fs::symlink_metadata(&host_path) else {
            // rm_rf doesn't error if path doesn't exist (like shell rm -rf)
            return Ok(());
        };

        if meta.is_dir() {
            fs::remove_dir_all(&host_path).map_err(Error::Io)
        } else {
            fs::remove_file(&host_path).map_err(Error::Io)
        }
    }
}

/// Resolve `guest_path` to a host path under `root`, following symlinks as a
/// `chroot(root)` would: absolute targets restart at `root`, `..` never climbs
/// above `root`. Components that do not exist yet (write/mkdir targets) are
/// appended lexically. The result never traverses a symlink that exists now.
/// Largest guest file `read_file` will load into memory.
pub(crate) const MAX_READ_FILE_SIZE: u64 = 1024 * 1024 * 1024;

/// Read a guest file into memory, refusing anything that is not a regular file
/// or is larger than `max` bytes.
///
/// A malicious image can plant FIFOs or device nodes where a config file is
/// expected: opening a FIFO blocks forever and `/dev/zero`-style nodes never
/// reach EOF, so an unchecked `fs::read` hangs or exhausts memory.
pub(crate) fn read_regular_file(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    // O_NONBLOCK keeps open(2) from blocking on a FIFO before we can inspect it.
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if meta.len() > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("file is {} bytes, limit is {}", meta.len(), max),
        ));
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max.saturating_add(1)).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "file grew past the read limit",
        ));
    }
    Ok(buf)
}

/// [`resolve_in_root`] for the parent directory, with the final component kept
/// as-is so a symlink there is not followed.
pub(crate) fn resolve_in_root_nofollow(root: &Path, guest_path: &str) -> Result<PathBuf> {
    let path = Path::new(guest_path);
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return resolve_in_root(root, guest_path);
    };
    Ok(resolve_in_root(root, &parent.to_string_lossy())?.join(name))
}

pub(crate) fn resolve_in_root(root: &Path, guest_path: &str) -> Result<PathBuf> {
    use std::collections::VecDeque;
    use std::ffi::OsString;
    use std::path::Component;

    const MAX_SYMLINK_HOPS: u32 = 40;

    fn components(p: &Path) -> VecDeque<OsString> {
        p.components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n.to_os_string()),
                Component::ParentDir => Some(OsString::from("..")),
                _ => None,
            })
            .collect()
    }

    let mut pending = components(Path::new(guest_path));
    let mut stack: Vec<OsString> = Vec::new();
    let mut hops = 0;
    let mut exists = true;

    while let Some(name) = pending.pop_front() {
        if name == ".." {
            stack.pop();
            continue;
        }
        if exists {
            let mut candidate = root.to_path_buf();
            candidate.extend(&stack);
            candidate.push(&name);
            match fs::symlink_metadata(&candidate) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    hops += 1;
                    if hops > MAX_SYMLINK_HOPS {
                        return Err(Error::InvalidOperation(format!(
                            "Too many levels of symbolic links: {}",
                            guest_path
                        )));
                    }
                    let target = fs::read_link(&candidate).map_err(Error::Io)?;
                    if target.is_absolute() {
                        stack.clear();
                    }
                    let mut head = components(&target);
                    head.append(&mut pending);
                    pending = head;
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => exists = false,
                Err(e) => return Err(Error::Io(e)),
            }
        }
        stack.push(name);
    }

    let mut out = root.to_path_buf();
    out.extend(&stack);
    Ok(out)
}

/// Does `guest_path` exist inside the guest rooted at `root`?
///
/// Symlinks are resolved as the guest would: absolute targets restart at `root`
/// (not the host's `/`), and `..` cannot climb above `root`.
pub(crate) fn guest_path_exists(root: &Path, guest_path: &str) -> bool {
    use std::collections::VecDeque;
    use std::ffi::OsString;
    use std::path::Component;

    const MAX_SYMLINK_HOPS: u32 = 40;

    let mut pending: VecDeque<OsString> = Path::new(guest_path)
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_os_string()),
            Component::ParentDir => Some(OsString::from("..")),
            _ => None,
        })
        .collect();
    let mut stack: Vec<OsString> = Vec::new();
    let mut hops = 0;

    while let Some(name) = pending.pop_front() {
        if name == ".." {
            stack.pop();
            continue;
        }
        let mut candidate = root.to_path_buf();
        candidate.extend(&stack);
        candidate.push(&name);
        let Ok(meta) = fs::symlink_metadata(&candidate) else {
            return false;
        };
        if meta.file_type().is_symlink() {
            hops += 1;
            if hops > MAX_SYMLINK_HOPS {
                return false;
            }
            let Ok(target) = fs::read_link(&candidate) else {
                return false;
            };
            if target.is_absolute() {
                stack.clear();
            }
            let mut head: VecDeque<OsString> = target
                .components()
                .filter_map(|c| match c {
                    Component::Normal(n) => Some(n.to_os_string()),
                    Component::ParentDir => Some(OsString::from("..")),
                    _ => None,
                })
                .collect();
            head.append(&mut pending);
            pending = head;
        } else {
            stack.push(name);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn read_regular_file_rejects_fifo_and_oversize() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("f");
        fs::write(&f, b"hello").unwrap();
        assert_eq!(read_regular_file(&f, 16).unwrap(), b"hello");
        assert!(read_regular_file(&f, 4).is_err());
        assert!(read_regular_file(dir.path(), 16).is_err());

        let fifo = dir.path().join("fifo");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        // Must return promptly instead of blocking on open(2).
        assert!(read_regular_file(&fifo, 16).is_err());
    }

    use super::*;

    #[test]
    fn test_file_ops_api_exists() {
        let _g = Guestfs::new().unwrap();
        // API structure tests
    }

    #[cfg(unix)]
    #[test]
    fn guest_path_exists_follows_absolute_symlinks_inside_the_guest() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("usr/lib")).unwrap();
        fs::write(root.join("bin/busybox"), b"").unwrap();
        fs::write(root.join("usr/lib/os-release"), b"ID=alpine\n").unwrap();
        fs::create_dir_all(root.join("etc")).unwrap();
        // Alpine layout: absolute and relative symlinks, plus a dangling and a looping one.
        symlink("/bin/busybox", root.join("bin/sh")).unwrap();
        symlink("../usr/lib/os-release", root.join("etc/os-release")).unwrap();
        symlink("/nowhere", root.join("bin/dangling")).unwrap();
        symlink("/bin/loop", root.join("bin/loop")).unwrap();

        assert!(guest_path_exists(root, "/bin/sh"));
        assert!(guest_path_exists(root, "/etc/os-release"));
        assert!(guest_path_exists(root, "/bin/busybox"));
        assert!(!guest_path_exists(root, "/bin/dangling"));
        assert!(!guest_path_exists(root, "/bin/loop"));
        assert!(!guest_path_exists(root, "/etc/missing"));
    }

    #[cfg(unix)]
    #[test]
    fn link_operations_act_on_the_link_not_its_target() {
        use crate::guestfs::handle::GuestfsState;
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(root.join("var/lib/dbus")).unwrap();
        fs::write(root.join("etc/machine-id"), b"abc\n").unwrap();
        symlink("/etc/machine-id", root.join("var/lib/dbus/machine-id")).unwrap();

        let mut g = Guestfs::new().unwrap();
        g.mount_root = Some(root.clone());
        g.mounted
            .insert("/dev/sda1".into(), root.display().to_string());
        g.state = GuestfsState::Ready;

        let dbus = "/var/lib/dbus/machine-id";
        assert!(g.is_symlink(dbus).unwrap());
        assert_eq!(g.readlink(dbus).unwrap(), "/etc/machine-id");
        assert!(g.is_file(dbus).unwrap(), "is_file still follows");

        g.rm(dbus).unwrap();
        assert!(root.join("etc/machine-id").is_file(), "target must survive");
        g.ln_s("/etc/machine-id", dbus).unwrap();
        g.ln_sf("/etc/machine-id", dbus).unwrap();
        assert!(!g.is_symlink("/etc/machine-id").unwrap(), "no self-loop");
        g.rm_rf(dbus).unwrap();
        assert!(root.join("etc/machine-id").is_file());

        // A dangling link can still be removed.
        symlink("/nowhere", root.join("etc/dangling")).unwrap();
        g.rm("/etc/dangling").unwrap();
        assert!(fs::symlink_metadata(root.join("etc/dangling")).is_err());
    }

    #[test]
    fn resolve_in_root_confines_symlinks_to_the_guest() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(root.join("usr/lib")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(root.join("usr/lib/os-release"), b"ID=x\n").unwrap();
        // absolute symlink to a guest file: must resolve inside the guest
        symlink("/usr/lib/os-release", root.join("etc/os-release")).unwrap();
        // dangling absolute symlink to a host-side location
        let host_target = outside.join("new.txt");
        symlink(&host_target, root.join("etc/evil")).unwrap();
        // relative escape
        symlink("../../../../../..", root.join("etc/up")).unwrap();

        let r = resolve_in_root(&root, "/etc/os-release").unwrap();
        assert_eq!(r, root.join("usr/lib/os-release"));

        let r = resolve_in_root(&root, "/etc/evil").unwrap();
        assert!(r.starts_with(&root), "escaped to {}", r.display());
        let r = resolve_in_root(&root, "/etc/up/outside/new.txt").unwrap();
        assert!(r.starts_with(&root), "escaped to {}", r.display());
        // non-existent suffix is appended
        let r = resolve_in_root(&root, "/etc/a/b/c").unwrap();
        assert_eq!(r, root.join("etc/a/b/c"));
        // loop
        symlink("/etc/loop", root.join("etc/loop")).unwrap();
        assert!(resolve_in_root(&root, "/etc/loop").is_err());
    }

    #[test]
    fn write_through_dangling_absolute_symlink_stays_in_guest() {
        use crate::guestfs::handle::GuestfsState;
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let host_target = outside.join("pwned.txt");
        symlink(&host_target, root.join("etc/evil")).unwrap();

        let mut g = Guestfs::new().unwrap();
        g.state = GuestfsState::Ready;
        g.mount_root = Some(root.clone());
        g.mounted
            .insert("/dev/fake1".into(), root.to_string_lossy().into_owned());
        let res = g.write("/etc/evil", b"x");
        let leaked = host_target.exists();
        // detach fake state so Drop does not try to unmount
        g.mounted.clear();
        g.mount_root = None;
        g.state = GuestfsState::Config;
        assert!(!leaked, "write() followed a guest symlink onto the host");
        let _ = res;
    }
}
