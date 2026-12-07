export interface CursorPage<T> {
  items: T[];
  next_cursor: string | null;
}
export interface EventFilters {
  topic_id?: string;
  topic_path?: string;
  from?: string;
  to?: string;
}

export interface EventListParams extends EventFilters {
  cursor?: string | null;
  limit?: number;
}

export interface EventItem {
  event_id: string;
  topic_id: string;
  topic_path: string;
  schema_version: number;
  received_at: string;
}
export interface EventDetail{
  event_id: string;
  topic_id: string;
  topic_path: string;
  schema_version: number;
  received_at: string;
  payload?:Record<string, unknown>;
  payload_redacted?:boolean,
  raw_payload?:string,
  error?:string,
}

export interface Delivery {
  delivery_id: string;
  event_id: string;
  topic_id: string;
  destination_id: string;
  status: string;
  error?:string;
  destination_config?:Record<string, unknown>;
  destination_config_redacted:boolean;
  current_attempt: number;
  created_at: string;
  updated_at: string;
}

export interface DeliveryAttempt {
  attempt_id: string;
  attempt_number: number;
  success: boolean;
  status_code: number | null;
  error: string | null;
  attempted_at: string;
  next_attempt_at:string,
  raw_response?:Record<string,unknown>,
}

export interface DeliveryAttemptsResponse {
  delivery: Delivery;
  attempts: DeliveryAttempt[];
  next_cursor: string | null;
}

export interface RetryDeliveryCommand {
  delivery_id: string;
  destination_id: string;
}

export interface RetryDeliveryCommandResponse {
  status: string;
  message_id: string;
}