//! A model file is untrusted input: a reference to data outside it is refused, and nothing is
//! read in the course of refusing it.

mod common;

use std::time::Duration;

use botshot_runner::{LoadError, load};
use common::*;
use tract_onnx::pb::tensor_proto::DataLocation;
use tract_onnx::pb::{ModelProto, StringStringEntryProto, TensorProto};

/// The probe with one more weight, whose bytes are said to live at `location`.
fn with_external_weight(location: &str) -> ModelProto {
    let mut model = probe();
    let graph = model.graph.as_mut().unwrap();
    graph.initializer.push(TensorProto {
        name: "secret".into(),
        dims: vec![1, 16],
        data_type: FLOAT as i32,
        data_location: Some(DataLocation::External as i32),
        external_data: vec![
            StringStringEntryProto {
                key: "location".into(),
                value: location.into(),
            },
            StringStringEntryProto {
                key: "length".into(),
                value: "64".into(),
            },
        ],
        ..Default::default()
    });
    graph
        .node
        .push(node("Add", &["state", "secret"], &["leaked"]));
    model
}

fn assert_refused(model: &ModelProto, location: &str) {
    match load(&encode(model), Duration::from_secs(5)) {
        Err(LoadError::NotAModel(detail)) => {
            assert!(
                detail.contains("separate file") && detail.contains(location),
                "{detail}"
            )
        }
        Err(other) => panic!("expected NotAModel, got {other:?}"),
        Ok(_) => panic!("a model with external data loaded"),
    }
}

#[test]
fn external_weights_are_refused() {
    for location in ["weights.bin", "../../etc/passwd", "/etc/passwd"] {
        assert_refused(&with_external_weight(location), location);
    }
}

/// A tensor inside a node attribute, such as a `Constant`'s value, is checked too.
#[test]
fn external_constants_are_refused() {
    let mut model = probe();
    let mut constant = node("Constant", &[], &["secret"]);
    constant.attribute.push(tract_onnx::pb::AttributeProto {
        name: "value".into(),
        r#type: tract_onnx::pb::attribute_proto::AttributeType::Tensor as i32,
        t: Some(TensorProto {
            name: "secret".into(),
            dims: vec![1],
            data_type: FLOAT as i32,
            data_location: Some(DataLocation::External as i32),
            external_data: vec![StringStringEntryProto {
                key: "location".into(),
                value: "constant.bin".into(),
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    model.graph.as_mut().unwrap().node.push(constant);
    assert_refused(&model, "constant.bin");
}

/// The reference points at a named pipe with no writer. Opening a pipe like that for reading
/// blocks until a writer appears, so if loading tried to read it, `load` would never return.
/// It returns, refused, and the pipe still has no reader.
#[cfg(unix)]
#[test]
fn refusing_external_data_reads_nothing() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::sync::mpsc;

    /// Removes the pipe's directory however the test ends.
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let dir =
        Scratch(std::env::temp_dir().join(format!("botshot-runner-fifo-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let pipe = dir.0.join("weights.bin");
    let path = CString::new(pipe.as_os_str().as_bytes()).unwrap();
    assert_eq!(
        unsafe { libc::mkfifo(path.as_ptr(), 0o600) },
        0,
        "mkfifo failed"
    );

    let (done, finished) = mpsc::channel();
    let model = encode(&with_external_weight(pipe.to_str().unwrap()));
    std::thread::spawn(move || {
        done.send(load(&model, Duration::from_secs(5)).err())
            .unwrap();
    });
    let refusal = finished
        .recv_timeout(Duration::from_secs(30))
        .expect("load blocked: it opened the pipe the model pointed at");
    assert!(
        matches!(refusal, Some(LoadError::NotAModel(_))),
        "{refusal:?}"
    );

    // Opening a pipe for writing without blocking fails with ENXIO when nobody has it open
    // for reading.
    let writer = unsafe { libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK) };
    let errno = std::io::Error::last_os_error().raw_os_error();
    if writer >= 0 {
        unsafe { libc::close(writer) };
    }
    assert_eq!(
        (writer, errno),
        (-1, Some(libc::ENXIO)),
        "something opened the pipe"
    );
}
