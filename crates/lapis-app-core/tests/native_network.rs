use lapis_app_core::{
    credentials::{CredentialError, ScopedCredentialStore, SecretBytes, SecretName},
    network::{self, NetworkAuthority, NetworkBroker},
    services::{Error, Result},
};
use lapis_app_protocol::{ErrorCode, ServiceError};
use lapis_plugin_jobs::{JobCredentialBinding, JobHost, JobNetworkGrant};
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
struct Secrets(AtomicUsize);
impl ScopedCredentialStore for Secrets {
    fn get(&self, name: &SecretName) -> std::result::Result<Option<SecretBytes>, CredentialError> {
        assert_eq!(name.as_str(), "api-key");
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Some(SecretBytes::new(b"synthetic-bank-key".to_vec())?))
    }
    fn set(&self, _: &SecretName, _: &SecretBytes) -> std::result::Result<(), CredentialError> {
        panic!("Read only")
    }
    fn delete(&self, _: &SecretName) -> std::result::Result<(), CredentialError> {
        panic!("Read only")
    }
}
struct Authority {
    runtime: tokio::runtime::Runtime,
    secrets: Arc<Secrets>,
    revoked: AtomicBool,
}
impl NetworkAuthority for Authority {
    fn runtime(&self) -> &tokio::runtime::Handle {
        self.runtime.handle()
    }
    fn check_admission(&self) -> Result<()> {
        if self.revoked.load(Ordering::Acquire) {
            Err(Error(ServiceError {
                code: ErrorCode::PermissionDenied,
                message: "Revoked".into(),
            }))
        } else {
            Ok(())
        }
    }
    fn credentials(&self) -> Result<Arc<dyn ScopedCredentialStore>> {
        Ok(self.secrets.clone())
    }
    fn mutation_started(&self) {
        panic!("Read-only fixture")
    }
    fn mutation_uncertain(&self) {
        panic!("Read-only fixture")
    }
}
#[test]
fn direct_native_consumer_uses_shared_custody_and_admission_without_a_job_owner() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let peer = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0);
            request.extend_from_slice(&chunk[..n]);
        }
        let request = String::from_utf8(request).unwrap();
        assert!(
            request
                .to_lowercase()
                .contains("x-api-key: synthetic-bank-key\r\n")
        );
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .unwrap();
    });
    let authority = Arc::new(Authority {
        runtime: tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap(),
        secrets: Arc::new(Secrets(AtomicUsize::new(0))),
        revoked: AtomicBool::new(false),
    });
    let grants = vec![JobNetworkGrant {
        origin: origin.clone(),
        methods: vec!["GET".into()],
        allow_private_network: true,
        credentials: vec![JobCredentialBinding {
            id: "api-key".into(),
            header: "x-api-key".into(),
            prefix: String::new(),
        }],
    }];
    let input = json!({"url":format!("{origin}/accounts"),"method":"GET","credential":"api-key"});
    let broker = NetworkBroker::new(authority.clone(), grants.clone()).unwrap();
    assert!(broker.invoke("state.load", json!(null)).is_err());
    let result = broker
        .invoke_until(
            "network.request",
            input.clone(),
            Instant::now() + Duration::from_secs(3),
        )
        .unwrap();
    assert_eq!(result["body"], "{}");
    assert!(!result.to_string().contains("synthetic-bank-key"));
    peer.join().unwrap();
    authority.revoked.store(true, Ordering::Release);
    assert_eq!(
        network::request(
            authority.as_ref(),
            input,
            &grants,
            Instant::now() + Duration::from_secs(3)
        )
        .unwrap_err()
        .code(),
        ErrorCode::PermissionDenied
    );
    assert_eq!(authority.secrets.0.load(Ordering::Relaxed), 1);
}
