//! 空会话只读取能力，不传入用户消息。所有刷新结果由单写者按顺序应用。
use super::*;
use std::sync::Mutex;
use tokio::task::JoinSet;

#[derive(Default, PartialEq, Eq)]
pub(super) enum Detection {
    #[default]
    Idle,
    Running,
    Repeat,
}

pub(super) fn invalidate(board: &mut Board) {
    for p in board.providers.values_mut() {
        p.models.clear();
        p.model_names.clear();
        p.model.clear();
        p.efforts.clear();
        p.quota.clear();
        p.images = false;
        p.image_support_known = false;
        p.catalog_status = CatalogStatus::Loading;
    }
}

fn replace(info: &mut Provider, models: Vec<ModelChoice>) {
    info.catalog_status = if models.is_empty() {
        CatalogStatus::Empty
    } else {
        CatalogStatus::Ready
    };
    info.model_names.clear();
    info.models = models
        .into_iter()
        .map(|ModelChoice { id, name }| {
            if !name.is_empty() && name != id {
                info.model_names.insert(id.clone(), name);
            }
            id
        })
        .collect();
}

pub(super) fn opened(
    info: &mut Provider,
    model: String,
    models: Vec<ModelChoice>,
    efforts: Vec<String>,
    images: bool,
) {
    info.model = model;
    replace(info, models);
    info.efforts = efforts;
    info.images = images;
    info.image_support_known = true;
}

fn update(info: &mut Provider, current: Option<Id>, models: Option<Vec<ModelChoice>>) {
    if let Some(value) = current {
        info.model = value;
    }
    if let Some(list) = models {
        replace(info, list);
    }
}

struct Catalog(Arc<Mutex<Provider>>);
impl Channel for Catalog {
    async fn signal(&self, signal: Signal) -> Result<Value> {
        let mut info = self
            .0
            .lock()
            .map_err(|_| Fault::internal("更新厂商状态失败"))?;
        match signal {
            Signal::Started {
                models,
                model,
                efforts,
                images,
                ..
            } => {
                opened(&mut info, model, models, efforts, images);
            }
            Signal::Quota(q) => info.quota = q,
            Signal::Model { current, models } => update(&mut info, current, models),
            _ => {}
        }
        Ok(Value::Null)
    }
    async fn cancelled(&self) {
        std::future::pending().await
    }
}

async fn discover(adapters: impl AgentPort, cwd: PathBuf, mut p: Provider) -> Provider {
    let req = SessionRequest {
        cwd,
        vendor: p.id.clone(),
        ..Default::default()
    };
    let state = Arc::new(Mutex::new(p.clone()));
    match adapters.run(req, Catalog(state.clone())).await {
        Ok(()) => {
            if let Ok(info) = state.lock()
                && info.image_support_known
            {
                return info.clone();
            }
            tracing::warn!("missing runtime catalog handshake");
        }
        Err(e) => tracing::warn!(code=?e.code,"runtime catalog unavailable"),
    }
    p.catalog_status = CatalogStatus::Failed;
    p
}

async fn probe_all(adapters: impl AgentPort + Clone, addr: Address) -> Result<()> {
    let providers = adapters.providers().await;
    addr.post(Event::Providers(providers.clone())).await?;
    let mut tasks = JoinSet::new();
    for p in providers.into_iter().filter(|p| p.available) {
        tasks.spawn(discover(
            adapters.clone(),
            addr.root.join("orchestrator"),
            p,
        ));
    }
    while let Some(entry) = tasks.join_next().await {
        match entry {
            Ok(p) => addr.post(Event::Catalog(p)).await?,
            Err(_) => tracing::warn!("runtime catalog task failed"),
        }
    }
    addr.post(Event::DetectionDone).await
}

impl Writer {
    pub(super) fn detect(&mut self) {
        if self.detection != Detection::Idle {
            self.detection = Detection::Repeat;
            return;
        }
        self.detection = Detection::Running;
        tokio::spawn(probe_all(self.adapters.clone(), self.addr.clone()));
    }

    pub(super) fn providers(&mut self, providers: Vec<Provider>) -> Result<()> {
        if self.detection == Detection::Repeat {
            return Ok(());
        }
        self.detected = true;
        self.change(|e| {
            for mut p in providers {
                if p.available {
                    p.catalog_status = CatalogStatus::Loading;
                }
                e.board.providers.insert(p.id.clone(), p);
            }
            Ok(())
        })
    }

    pub(super) fn catalog(&mut self, mut p: Provider) -> Result<()> {
        // 真正运行的根会话已报告新列表时，较慢的探测不再覆盖它。
        if self.detection == Detection::Repeat
            || !self.board.providers.get(&p.id).is_some_and(|v| {
                v.available && p.version == v.version && v.catalog_status == CatalogStatus::Loading
            })
        {
            return Ok(());
        }
        self.change(|e| {
            let info = e.board.providers.get_mut(&p.id).unwrap();
            if p.quota.is_empty() {
                p.quota = std::mem::take(&mut info.quota);
            }
            *info = p;
            Ok(())
        })
    }

    pub(super) fn detection_done(&mut self) -> Result<()> {
        if std::mem::take(&mut self.detection) == Detection::Repeat {
            self.detect();
        } else if self
            .board
            .providers
            .values()
            .any(|p| p.catalog_status == CatalogStatus::Loading)
        {
            self.change(|e| {
                for p in e.board.providers.values_mut() {
                    if p.catalog_status == CatalogStatus::Loading {
                        p.catalog_status = CatalogStatus::Failed;
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    pub(super) fn model_changed(
        &mut self,
        task: &str,
        current: Option<Id>,
        models: Option<Vec<ModelChoice>>,
    ) -> Result<()> {
        let vendor = &self.runs[task].vendor;
        let changed = self
            .board
            .providers
            .get(vendor)
            .filter(|p| p.available)
            .and_then(|info| {
                let mut next = info.clone();
                update(&mut next, current.clone(), models);
                (next != *info).then_some(next)
            });
        let previous = if task == ORCHESTRATOR {
            self.board
                .ideas
                .get(&self.board.reception.current)
                .map(|i| &i.actual_model)
        } else {
            self.board.tasks.get(task).map(|t| &t.actual_model)
        };
        let model = current.filter(|m| previous.is_some_and(|old| old != m));
        if changed.is_none() && model.is_none() {
            return Ok(());
        }
        self.change(|e| {
            if let Some(info) = changed {
                e.board.providers.insert(info.id.clone(), info);
            }
            if let Some(model) = model {
                if task == ORCHESTRATOR {
                    if let Some(idea) = e.board.ideas.get_mut(&e.board.reception.current) {
                        idea.actual_model = model;
                    }
                } else {
                    e.change(task)?.actual_model = model;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
