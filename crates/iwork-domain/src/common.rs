/// 保留旧存储的三个磁盘目录。新附件与交付制品分开，历史私有区不对外提供。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtifactArea {
    Artifacts,
    Attachments,
    /// 凭据附件存档，任何查询都读不到
    Private,
}
