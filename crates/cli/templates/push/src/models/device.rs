use laravel::model::model;
use laravel::time::Timestamp;

/// A phone that registered for push notifications.
#[model]
pub struct Device {
    pub id: i64,
    pub user_id: i64,
    pub token: String,
    pub platform: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
