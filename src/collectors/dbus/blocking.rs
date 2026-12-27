// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! The few synchronous D-Bus calls the collectors make. zbus 6 is async only.
//!
//! Like zbus's old blocking API, this must not be called from inside an async
//! task; use `spawn_blocking` there.

use std::future::Future;
use std::sync::OnceLock;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{DynamicDeserialize, DynamicType, Type};

/// One background worker drives every connection made here.
fn wait<F: Future>(future: F) -> F::Output {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("guestkit-dbus")
                .enable_all()
                .build()
                .expect("start the D-Bus runtime")
        })
        .block_on(future)
}

pub struct Connection(zbus::Connection);

impl Connection {
    pub fn system() -> zbus::Result<Self> {
        wait(zbus::Connection::system()).map(Self)
    }
}

pub struct Proxy<'a>(zbus::Proxy<'a>);

impl<'a> Proxy<'a> {
    pub fn new(
        conn: &Connection,
        destination: &'a str,
        path: &'a str,
        interface: &'a str,
    ) -> zbus::Result<Self> {
        wait(zbus::Proxy::new(&conn.0, destination, path, interface)).map(Self)
    }

    /// A proxy that reads nothing up front and caches no properties.
    pub fn uncached(
        conn: &Connection,
        destination: &'a str,
        path: &'a str,
        interface: &'a str,
    ) -> zbus::Result<Self> {
        let builder = zbus::proxy::Builder::<zbus::Proxy<'a>>::new(&conn.0)
            .destination(destination)
            .path(path)
            .interface(interface)
            .cache_properties(CacheProperties::No);
        wait(builder.build()).map(Self)
    }

    pub fn call<B, R>(&self, method: &str, body: &B) -> zbus::Result<R>
    where
        B: serde::Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        wait(self.0.call(method, body))
    }

    pub fn get_property<T>(&self, name: &str) -> zbus::Result<T>
    where
        T: serde::de::DeserializeOwned + Type,
    {
        wait(self.0.get_property(name))
    }
}
