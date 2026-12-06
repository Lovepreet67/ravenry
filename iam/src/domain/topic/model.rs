pub struct NewTopic {
    pub name: String,
    pub description: Option<String>,
    pub path: String,
    pub tenant_id: uuid::Uuid,
    pub created_by: String,
}
