use uuid::Uuid;

pub struct NewTenant {
    pub name: String,
    pub slug: String,
    pub default_role_id: Uuid,
    pub is_active: bool,
}
