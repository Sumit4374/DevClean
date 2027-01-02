use super::*;
use std::{
    io::{Read, Write},
    os::unix::{
        fs::{PermissionsExt, symlink},
        net::UnixListener,
    },
    sync::Arc,
    thread,
};
use tempfile::tempdir;

fn socket() -> (tempfile::TempDir, UnixListener, OwnedFd) {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("engine.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let fd = probe(&path, geteuid().as_raw()).unwrap();
    (tmp, listener, fd)
}

fn mock(endpoint: Endpoint, responses: Vec<(&'static str, String)>) -> Result<Inventory> {
    let (_tmp, listener, fd) = socket();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        for (path, body) in responses {
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            let (mut stream, _) = loop {
                match listener.accept() {
                    Err(err)
                        if err.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(1))
                    }
                    result => break result.unwrap(),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = String::new();
            let mut buffer = [0; 1024];
            while !request.ends_with("\r\n\r\n") {
                let n = stream.read(&mut buffer).unwrap();
                assert_ne!(n, 0);
                request.push_str(std::str::from_utf8(&buffer[..n]).unwrap());
            }
            assert_eq!(
                request,
                format!(
                    "GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
                )
            );
            stream.write_all(body.as_bytes()).unwrap();
        }
    });
    let report = inspect(
        endpoint,
        &fd,
        &Control::default(),
        Duration::from_secs(3),
        || Ok(()),
    );
    server.join().unwrap();
    report
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn docker(body: &str) -> Result<Inventory> {
    mock(
        Endpoint::DockerRootless,
        vec![
            (
                "/version",
                ok(r#"{"Version":"27.1","ApiVersion":"1.47","MinAPIVersion":"1.41"}"#),
            ),
            ("/v1.47/system/df", ok(body)),
        ],
    )
}

#[test]
fn discovery_is_passive_and_rejects_missing_inaccessible_and_aliased_sockets() {
    assert_eq!(Endpoint::ALL.len(), 4);
    let (tmp, listener, _fd) = socket();
    let path = tmp.path().join("engine.sock");
    let uid = geteuid().as_raw();
    assert_eq!(
        probe(&tmp.path().join("missing"), uid).unwrap_err(),
        Availability::Missing
    );
    assert_eq!(probe(tmp.path(), uid).unwrap_err(), Availability::Invalid);
    assert_eq!(
        probe(&path, uid.wrapping_add(1)).unwrap_err(),
        Availability::Invalid
    );
    let alias = tmp.path().join("alias");
    symlink(&path, &alias).unwrap();
    assert_eq!(probe(&alias, uid).unwrap_err(), Availability::Invalid);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(probe(&path, uid).unwrap_err(), Availability::Inaccessible);
    listener.set_nonblocking(true).unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(Endpoint::Docker.path(), Path::new("/run/docker.sock"));
    assert_eq!(
        Endpoint::Podman.path(),
        Path::new("/run/podman/podman.sock")
    );
    assert_eq!(
        Endpoint::DockerRootless.path(),
        PathBuf::from(format!("/run/user/{uid}/docker.sock"))
    );
    assert_eq!(
        Endpoint::PodmanRootless.path(),
        PathBuf::from(format!("/run/user/{uid}/podman/podman.sock"))
    );
    assert!(serde_json::from_str::<Endpoint>(r#""tcp://remote:2375""#).is_err());
}

#[test]
fn legacy_docker_preserves_shared_layers_persistent_data_and_unknowns() {
    let r = docker(r#"{
        "LayersSize":140,
        "Images":[{"Id":"a","RepoTags":["service:latest"],"Created":1700000000,"Size":100,"SharedSize":60,"Containers":1},
                  {"Id":"b","RepoTags":["<none>:<none>"],"Size":100,"SharedSize":60,"Containers":0}],
        "Containers":[{"Id":"run","Names":["/web"],"State":"running","Image":"service:latest","SizeRw":23,"Mounts":[{"Type":"volume","Name":"db"},{"Type":"bind","Source":"private"}],"Command":"secret"},
                      {"Id":"stop","Names":["/worker"],"State":"exited","SizeRw":-1,"Mounts":[{"Type":"volume","Name":"db"}],"Labels":{"key":"secret"}}],
        "Volumes":[{"Name":"db","Driver":"local","UsageData":{"RefCount":2,"Size":50}},{"Name":"backup","UsageData":{"RefCount":0,"Size":-1}}],
        "BuildCache":[{"ID":"x","Size":12,"InUse":false,"Shared":true,"LastUsedAt":"2026-01-01T00:00:00Z"}]
    }"#).unwrap();
    assert_eq!(r.images.total, Some(140));
    assert_eq!(r.images.reclaimable, None);
    assert_eq!(r.build_cache.reclaimable, None);
    let images = r.images.items.as_ref().unwrap();
    assert_eq!(images[0].unique_size, Some(40));
    assert_eq!(images[0].classes, ["Active", "Shared"]);
    assert_eq!(images[1].classes, ["Unreferenced", "Shared"]);
    assert_eq!(images[1].tags, Some(vec![]));
    let containers = r.containers.items.as_ref().unwrap();
    assert_eq!(containers[0].classes, ["Active"]);
    assert_eq!(containers[1].classes, ["Inactive"]);
    assert_eq!(containers[1].size, None);
    let volumes = r.volumes.items.as_ref().unwrap();
    assert_eq!(volumes[0].containers.as_ref().unwrap(), &["web", "worker"]);
    assert_eq!(volumes[0].classes, ["Persistent data", "Active", "Shared"]);
    assert_eq!(volumes[1].classes, ["Persistent data", "Unreferenced"]);
    assert_eq!(volumes[1].size, None);
    let cache = &r.build_cache.items.as_ref().unwrap()[0];
    assert_eq!(cache.classes, ["Inactive", "Shared"]);
    assert_eq!(cache.last_used, Some(1767225600));
    let output = serde_json::to_string(&r).unwrap();
    assert!(!output.contains("secret") && !output.contains("private"));
    assert!(!output.contains("allocated") && !output.contains("reclaimableBytes"));
}

#[test]
fn modern_docker_negotiates_verbose_usage_and_preserves_explicit_zero() {
    let content = r#"{"ImageUsage":{"TotalSize":55,"Reclaimable":7,"Items":[]},"ContainerUsage":{"Items":[]},"VolumeUsage":{"Items":[]},"BuildCacheUsage":{"TotalSize":82,"Reclaimable":0,"Items":[{"ID":"slot","InUse":true}]}}"#;
    let body = format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{content}\r\n0\r\n\r\n",
        content.len()
    );
    let r = mock(
        Endpoint::Docker,
        vec![
            (
                "/version",
                ok(r#"{"ApiVersion":"1.55","MinAPIVersion":"1.44","Version":"30"}"#),
            ),
            ("/v1.52/system/df?verbose=1", body),
        ],
    )
    .unwrap();
    assert_eq!(r.images.total, Some(55));
    assert_eq!(r.images.reclaimable, Some(7));
    assert_eq!(r.build_cache.reclaimable, Some(0));
    assert_eq!(r.containers.total, None);
    assert_eq!(r.build_cache.items.unwrap()[0].size, None);
}

#[test]
fn podman_deduplicates_tags_and_joins_mount_and_driver_metadata() {
    let r = mock(Endpoint::PodmanRootless, vec![
        ("/v4.0.0/libpod/version", ok(r#"{"Version":"5.2.0"}"#)),
        ("/v4.0.0/libpod/system/df", ok(r#"{"ImagesSize":90,
        "Images":[{"ImageID":"a","Repository":"demo","Tag":"one","Size":90,"UniqueSize":50,"SharedSize":40,"Containers":1},
                  {"ImageID":"a","Repository":"demo","Tag":"two","Size":90,"UniqueSize":50,"SharedSize":40,"Containers":1}],
        "Containers":[{"ContainerID":"b","Names":"test","Status":"stopped","Image":"a","Created":"2024-01-01T00:00:00Z","RWSize":6,"LocalVolumes":1,"Command":["secret"]}],
        "Volumes":[{"VolumeName":"db","Links":1,"Size":86,"ReclaimableSize":0}]}"#)),
        ("/v1.40/containers/json?all=1", ok(r#"[{"Id":"b","Mounts":[{"Type":"volume","Name":"db"}]}]"#)),
        ("/v4.0.0/libpod/volumes/json", ok(r#"[{"Name":"db","Driver":"local","Options":{"key":"secret"}}]"#)),
    ]).unwrap();
    assert_eq!(r.images.total, Some(90));
    let images = r.images.items.as_ref().unwrap();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].tags.as_ref().unwrap(), &["demo:one", "demo:two"]);
    let containers = r.containers.items.as_ref().unwrap();
    assert_eq!(containers[0].size, Some(6));
    assert_eq!(containers[0].created, Some(1704067200));
    assert_eq!(containers[0].classes, ["Inactive"]);
    let volume = &r.volumes.items.as_ref().unwrap()[0];
    assert_eq!(volume.driver.as_deref(), Some("local"));
    assert_eq!(volume.containers.as_ref().unwrap(), &["test"]);
    assert_eq!(volume.reclaimable, Some(0));
    assert!(r.build_cache.items.is_none());
    assert!(!serde_json::to_string(&r).unwrap().contains("secret"));
}

#[test]
fn partial_and_contradictory_data_stays_unknown() {
    let r = docker(r#"{"Images":[{"Id":"a","Size":12,"SharedSize":20}],"Containers":[{"Id":"c","Mounts":[{"Type":"volume","Name":"db"}]}],"Volumes":[{"Name":"db","UsageData":{"RefCount":0}}]}"#).unwrap();
    assert!(r.images.items.unwrap()[0].unique_size.is_none());
    assert!(r.volumes.items.unwrap()[0].classes.contains(&"Unknown"));
    assert!(!r.warnings.is_empty());
    let r = mock(
        Endpoint::Podman,
        vec![
            ("/v4.0.0/libpod/version", ok(r#"{"Version":"4.9.0"}"#)),
            (
                "/v4.0.0/libpod/system/df",
                ok(r#"{"Containers":[{"ContainerID":"c","LocalVolumes":1}]}"#),
            ),
            (
                "/v1.40/containers/json?all=1",
                "HTTP/1.1 403 Forbidden\r\n\r\n".into(),
            ),
        ],
    )
    .unwrap();
    assert!(r.containers.items.unwrap()[0].volumes.is_none());
    assert!(r.images.items.is_none());
    assert!(!r.warnings.is_empty());
    assert!(docker("{}").is_err());
}

#[test]
fn incompatible_and_malformed_engines_fail_without_leaking_payloads() {
    for version in [
        r#"{"ApiVersion":"1.39"}"#,
        r#"{"ApiVersion":"1.55","MinAPIVersion":"1.54"}"#,
        r#"{"ApiVersion":"1.47","MinAPIVersion":"1.48"}"#,
        r#"{"ApiVersion":"1.42","Components":[{"Name":"Podman Engine"}]}"#,
    ] {
        assert!(mock(Endpoint::Docker, vec![("/version", ok(version))]).is_err());
    }
    assert!(
        mock(
            Endpoint::Podman,
            vec![("/v4.0.0/libpod/version", ok(r#"{"Version":"3.0.0"}"#))]
        )
        .is_err()
    );
    for data in [
        "HTTP/1.1 404 Unknown\r\n\r\nsecret",
        "HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n{}",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n",
    ] {
        let err = mock(Endpoint::Docker, vec![("/version", data.into())]).unwrap_err();
        assert!(!err.contains("secret"));
    }
}

#[test]
fn cancellation_deadlines_and_inactive_service_guard_stop_requests() {
    let (_tmp, listener, fd) = socket();
    let control = Arc::new(Control::default());
    assert!(
        inspect(
            Endpoint::Docker,
            &fd,
            &control,
            Duration::from_secs(1),
            || Err("inactive".into())
        )
        .is_err()
    );
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
    let timeout = inspect(
        Endpoint::Docker,
        &fd,
        &control,
        Duration::from_millis(35),
        || Ok(()),
    )
    .unwrap_err();
    assert!(timeout.contains("timed out"));
    let other = control.clone();
    let cancel = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        other.cancel().unwrap();
    });
    let result = inspect(
        Endpoint::Docker,
        &fd,
        &control,
        Duration::from_secs(2),
        || Ok(()),
    );
    cancel.join().unwrap();
    assert!(result.is_err());
    assert_eq!(control.status().phase, crate::session::Phase::Cancelling);
}

#[test]
fn record_limit_is_enforced_during_deserialization() {
    let json = format!("[{}]", vec!["{}"; MAX_RECORDS + 1].join(","));
    assert!(serde_json::from_str::<Records<docker::Container>>(&json).is_err());
}

#[test]
fn large_inventory_keeps_each_image_and_only_the_engine_total() {
    let images = (0..5000)
        .map(|i| serde_json::json!({"Id":format!("id{i}"),"Size":100,"SharedSize":99}))
        .collect::<Vec<_>>();
    let input = serde_json::json!({"Images":images,"LayersSize":5099,"Containers":[],"Volumes":[],"BuildCache":[]});
    let r = docker(&input.to_string()).unwrap();
    assert_eq!(r.images.items.unwrap().len(), 5000);
    assert_eq!(r.images.total, Some(5099));
}
