use super::*;

#[derive(Clone)]
struct Probe(Arc<tokio::sync::Notify>);

impl AgentPort for Probe {
    async fn providers(&self) -> Vec<Provider> {
        ["first", "second", "no_list", "incomplete", "offline"]
            .into_iter()
            .map(|id| Provider {
                id: id.into(),
                available: id != "offline",
                ..Default::default()
            })
            .collect()
    }

    async fn run(&self, req: SessionRequest, channel: impl Channel) -> Result<()> {
        assert!(req.input.is_empty() && req.tools.is_empty() && req.model.is_empty());
        assert!(req.session.is_empty() && req.prompt.is_empty() && req.images.is_empty());
        assert!(req.cwd.ends_with("orchestrator"));
        match req.vendor.as_str() {
            "first" => self.0.notified().await,
            "second" => return Err(Fault::unavailable("example private detail")),
            "incomplete" => return Ok(()),
            "no_list" => (),
            _ => panic!("unavailable provider must not be called"),
        }
        let models = if req.vendor == "first" {
            vec![ModelChoice {
                id: "x/y".into(),
                name: "model 9".into(),
            }]
        } else {
            vec![]
        };
        channel
            .signal(Signal::Started {
                session: "no-history".into(),
                model: "active".into(),
                models,
                efforts: vec!["level".into()],
                images: false,
            })
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn a3_missing_handshake_empty_and_error_are_distinct_and_probes_do_not_block_one_another() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_owned();
    let (tx, mut rx) = mpsc::channel(1);
    let addr = Address {
        tx,
        view: Arc::new(RwLock::new((0, Arc::new(Board::default())))),
        files: Files(root.clone()),
        path: root.join("db"),
        root,
    };
    let probe = Probe(Default::default());
    let run = tokio::spawn(probe_all(probe.clone(), addr));
    async fn receive(rx: &mut mpsc::Receiver<Event>) -> Option<Event> {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("catalog delivery")
    }
    assert!(matches!(receive(&mut rx).await, Some(Event::Providers(p)) if p.len()==5));
    let mut responses = BTreeMap::new();
    for _ in 0..3 {
        let Some(Event::Catalog(p)) = receive(&mut rx).await else {
            panic!()
        };
        assert!(p.models.is_empty());
        assert!(p.reason.is_empty());
        responses.insert(p.id, p.catalog_status);
    }
    assert_eq!(responses["second"], CatalogStatus::Failed);
    assert_eq!(responses["incomplete"], CatalogStatus::Failed);
    assert_eq!(responses["no_list"], CatalogStatus::Empty);
    probe.0.notify_one();
    let Some(Event::Catalog(p)) = receive(&mut rx).await else {
        panic!()
    };
    assert_eq!(p.id, "first");
    assert_eq!(p.catalog_status, CatalogStatus::Ready);
    assert_eq!(p.models, ["x/y"]);
    assert_eq!(p.model_names["x/y"], "model 9");
    assert_eq!(p.efforts, ["level"]);
    assert!(matches!(receive(&mut rx).await, Some(Event::DetectionDone)));
    run.await.unwrap().unwrap();
}

#[test]
fn a3_old_projections_have_no_catalog_metadata_and_unknown_names_stay_ids() {
    let mut p = Provider::default();
    let old = serde_json::to_value(&p).unwrap();
    assert!(old.get("catalog_status").is_none());
    assert!(old.get("model_names").is_none());
    assert_eq!(serde_json::from_value::<Provider>(old).unwrap(), p);
    let choices = [("X", ""), ("x", "x"), ("nv", "New version")]
        .into_iter()
        .map(|(id, name)| ModelChoice {
            id: id.into(),
            name: name.into(),
        })
        .collect();
    opened(&mut p, "x".into(), choices, vec![], false);
    assert_eq!(p.models, ["X", "x", "nv"]);
    assert_eq!(p.model_names.len(), 1);
    assert_eq!(p.model_names["nv"], "New version");
    update(&mut p, Some("effective".into()), None);
    assert_eq!(p.models, ["X", "x", "nv"]);
    update(&mut p, None, Some(vec![]));
    assert_eq!(p.model, "effective");
    assert!(p.model_names.is_empty());
    assert!(p.models.is_empty());
    assert_eq!(p.catalog_status, CatalogStatus::Empty);
}

#[tokio::test]
async fn ac33_unknown_image_support_is_distinct_from_a_negative_handshake() {
    let state = Arc::new(Mutex::new(Provider::default()));
    let catalog = Catalog(state.clone());
    let old = serde_json::to_value(Provider::default()).unwrap();
    assert!(old.get("image_support_known").is_none());
    assert!(
        !serde_json::from_value::<Provider>(old)
            .unwrap()
            .image_support_known
    );
    for images in [false, true] {
        catalog
            .signal(Signal::Started {
                session: "s".into(),
                model: "m".into(),
                models: vec![],
                efforts: vec![],
                images,
            })
            .await
            .unwrap();
        let info = state.lock().unwrap();
        assert!(info.image_support_known);
        assert_eq!(info.images, images);
    }
}
