pub mod groups {
    pub const STREAM_WORKER: &str = "stream-worker";
    pub const DELIVERY_WORKER: &str = "delivery-worker";
    pub const MUNNIN: &str = "munnin";
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Events,
    EventsDlq,
    EventsError,
    DestinationDeliveries,
    DestinationOutcomes,
    DestinationDlq,
}

impl StreamKind {
    /// Every group that must ack an entry before it is deleted.
    pub const fn groups(self) -> &'static [&'static str] {
        match self {
            Self::Events => &[groups::STREAM_WORKER, groups::MUNNIN],
            Self::DestinationDeliveries => &[groups::DELIVERY_WORKER, groups::MUNNIN],
            Self::EventsDlq
            | Self::EventsError
            | Self::DestinationOutcomes
            | Self::DestinationDlq => &[groups::MUNNIN],
        }
    }
}
