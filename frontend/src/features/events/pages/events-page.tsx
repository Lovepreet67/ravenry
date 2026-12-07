import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  ChevronDown,
  ChevronRight,
  Activity,
  RadioTower,
  Send,
  Clock,
  RefreshCw,
  RotateCw,
  Filter,
  RotateCcw,
  Search,
} from "lucide-react";

import {
  listEvents,
  getEvent,
  listDeliveries,
  listDeliveryAttempts,
  retryDelivery,
} from "@/features/events/api";
import type {
  Delivery,
  DeliveryAttempt,
  EventFilters,
  EventItem,
  RetryDeliveryCommand,
} from "@/features/events/types";
import { getApiErrorMessage } from "@/lib/api-error";
import { listTopics } from "@/features/topics/api";

const PAGE_SIZE = 10;

function formatDate(value: string) {
  return new Date(value).toLocaleString();
}

function shortId(value: string) {
  return `${value.slice(0, 8)}…`;
}

function toRFC3339(value: string): string | undefined {
  if (!value) return undefined;

  const date = new Date(value);

  if (Number.isNaN(date.getTime())) return undefined;

  return date.toISOString();
}


function StatusBadge({ status }: { status: string }) {
  const normalized = status.toLowerCase();

  const styles =
    normalized === "success"
      ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-400"
      : normalized === "failed"
        ? "border-red-500/30 bg-red-500/10 text-red-400"
        : "border-amber-500/30 bg-amber-500/10 text-amber-400";

  return (
    <span
      className={`inline-flex rounded-full border px-2.5 py-1 text-xs font-medium ${styles}`}
    >
      {status}
    </span>
  );
}

function AttemptsPanel({
  tenantId,
  deliveryId,
}: {
  tenantId: string;
  deliveryId: string;
}) {
  const attemptsQuery = useQuery({
    queryKey: ["delivery-attempts", tenantId, deliveryId],
    queryFn: () =>
      listDeliveryAttempts(tenantId, deliveryId, { limit: PAGE_SIZE }),
  });

  if (attemptsQuery.isPending) {
    return (
      <p className="p-4 text-sm text-muted-foreground">Loading attempts...</p>
    );
  }

  if (attemptsQuery.isError) {
    return (
      <p role="alert" className="p-4 text-sm text-red-400">
        {getApiErrorMessage(attemptsQuery.error)}
      </p>
    );
  }

  const attempts: DeliveryAttempt[] = attemptsQuery.data.attempts;

  if (attempts.length === 0) {
    return (
      <p className="p-4 text-sm text-muted-foreground">No attempts found.</p>
    );
  }

  return (
    <div className="space-y-3 p-4">
      {attempts.map((attempt) => (
        <div
          key={attempt.attempt_id}
          className="rounded-lg border border-border bg-background p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <span className="text-sm font-semibold">
                Attempt #{attempt.attempt_number}
              </span>
              <StatusBadge status={attempt.success ? "success" : "failed"} />
            </div>
            <span className="text-xs text-muted-foreground">
              {formatDate(attempt.attempted_at)}
            </span>
          </div>

          <div className="mt-3 flex items-center justify-between gap-4 text-sm">
            <span className="text-muted-foreground">
              HTTP status:{" "}
              <span className="font-medium text-foreground">
                {attempt.status_code ?? "—"}
              </span>
            </span>

            {attempt.next_attempt_at && (
              <span className="text-right text-muted-foreground">
                Next retry at:{" "}
                <span className="font-medium text-foreground">
                  {attempt.next_attempt_at}
                </span>
              </span>
            )}
          </div>

          {attempt.error && (
            <pre className="mt-3 overflow-x-auto whitespace-pre-wrap rounded-md bg-card p-3 text-xs text-red-300">
              {attempt.error}
            </pre>
          )}
          {attempt.raw_response && (
            <pre className="mt-2 max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap break-all">
              {JSON.stringify(attempt.raw_response, null, 2)}
            </pre>
          )}
        </div>
      ))}
    </div>
  );
}

function DeliveryRow({
  tenantId,
  delivery,
  expanded,
  onToggle,
}: {
  tenantId: string;
  delivery: Delivery;
  expanded: boolean;
  onToggle: () => void;
}) {
  const queryClient = useQueryClient();

  const retryMutation = useMutation({
    mutationFn: (command: RetryDeliveryCommand) =>
      retryDelivery(tenantId, command),

    onSuccess: (_) => {
      toast.success("Delivery retry initiated successfully");

      // Update the cached delivery status immediately
      queryClient.setQueriesData(
        { queryKey: ["event-deliveries", tenantId] },
        (oldData: any) => {
          if (!oldData?.items) return oldData;

          return {
            ...oldData,
            items: oldData.items.map((item: Delivery) =>
              item.delivery_id === delivery.delivery_id
                ? {
                  ...item,
                  status: "pending",
                }
                : item,
            ),
          };
        },
      );
    },

    onError: (error) => {
      toast.error(getApiErrorMessage(error));
    },
  });
  return (
    <div className="border-t border-border">
      <div
        role="button"
        tabIndex={0}
        onClick={onToggle}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            onToggle();
          }
        }}
        className="flex w-full cursor-pointer flex-wrap items-center gap-3 px-5 py-4 text-left transition-colors hover:bg-card/70"
      >
        {expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
        <Send size={16} className="text-muted-foreground" />

        <span className="font-mono text-xs">
          {shortId(delivery.delivery_id)}
        </span>

        <StatusBadge status={delivery.status} />

        <span className="text-xs text-muted-foreground">
          Attempts: {delivery.current_attempt}
        </span>

        <div className="ml-auto flex items-center gap-3">
          {delivery.status === "failed" && (
            <button
              type="button"
              disabled={retryMutation.isPending}
              onClick={(e) => {
                e.stopPropagation();

                retryMutation.mutate({
                  delivery_id: delivery.delivery_id,
                  destination_id: delivery.destination_id,
                });
              }}
              className="inline-flex items-center gap-1.5 rounded-md border border-border bg-background px-2.5 py-1 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground disabled:cursor-not-allowed disabled:opacity-50"
            >
              <RotateCw
                size={12}
                className={retryMutation.isPending ? "animate-spin" : ""}
              />

              {retryMutation.isPending ? "Retrying..." : "Retry"}
            </button>
          )}

          <span className="text-xs text-muted-foreground">
            {formatDate(delivery.updated_at)}
          </span>
        </div>
      </div>
      {expanded && (
        <>
          <div className="grid gap-3 p-4 text-xs sm:grid-cols-2">
            <div>
              <p className="text-muted-foreground">Delivery ID</p>
              <p className="mt-1 break-all font-mono">{delivery.delivery_id}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Destination ID</p>
              <p className="mt-1 break-all font-mono">{delivery.destination_id}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Event ID</p>
              <p className="mt-1 break-all font-mono">{delivery.event_id}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Topic ID</p>
              <p className="mt-1 break-all font-mono">{delivery.topic_id}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Status</p>
              <p className="mt-1 font-medium">{delivery.status}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Current Attempt</p>
              <p className="mt-1 font-mono">{delivery.current_attempt}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Created</p>
              <p className="mt-1">{formatDate(delivery.created_at)}</p>
            </div>

            <div>
              <p className="text-muted-foreground">Last Updated</p>
              <p className="mt-1">{formatDate(delivery.updated_at)}</p>
            </div>

            {delivery.error && (
              <div className="sm:col-span-2">
                <p className="text-muted-foreground">Error</p>
                <p className="mt-1 whitespace-pre-wrap break-all font-mono text-destructive">
                  {delivery.error}
                </p>
              </div>
            )}

            <div className="sm:col-span-2">
              <p className="text-muted-foreground">Destination Configuration</p>

              {delivery.destination_config_redacted ? (
                <div className="mt-2 rounded-md border border-yellow-500/20 bg-yellow-500/5 p-3">
                  <p className="text-muted-foreground">
                    Destination configuration has been redacted because you don't have
                    permission to view it.
                  </p>
                </div>
              ) : delivery.destination_config ? (
                <pre className="mt-2 max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap break-all">
                  {JSON.stringify(delivery.destination_config, null, 2)}
                </pre>
              ) : (
                <p className="mt-1 text-muted-foreground">No destination configuration available.</p>
              )}
            </div>
          </div>

          <div className="border-t border-border">
            <div className="flex items-center gap-2 px-4 pt-4">
              <Clock size={15} />
              <h4 className="text-sm font-semibold">Delivery attempts</h4>
            </div>

            <AttemptsPanel
              tenantId={tenantId}
              deliveryId={delivery.delivery_id}
            />
          </div>
        </>
      )}
    </div>
  );
}

function EventRow({
  tenantId,
  event,
  expanded,
  expandedDeliveryId,
  onToggle,
  onToggleDelivery,
}: {
  tenantId: string;
  event: EventItem;
  expanded: boolean;
  expandedDeliveryId: string | null;
  onToggle: () => void;
  onToggleDelivery: (deliveryId: string) => void;
}) {
  const deliveriesQuery = useQuery({
    queryKey: ["event-deliveries", tenantId, event.event_id],
    queryFn: () =>
      listDeliveries(tenantId, event.event_id, { limit: PAGE_SIZE }),
    enabled: expanded,
  });
  const eventDetailQuery = useQuery({
    queryKey: ["event-detail", tenantId, event.event_id],
    queryFn: () => getEvent(tenantId, event.event_id),
    enabled: expanded
  });

  return (
    <div className="overflow-hidden rounded-xl border border-border bg-card">
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full flex-wrap items-center gap-3 p-4 text-left transition-colors hover:bg-background/50"
      >
        {expanded ? <ChevronDown size={17} /> : <ChevronRight size={17} />}
        <RadioTower size={17} className="text-muted-foreground" />

        <div className="min-w-0 flex-1">
          <p className="font-medium">{event.topic_path}</p>
          <p className="mt-1 truncate font-mono text-xs text-muted-foreground">
            {event.event_id}
          </p>
        </div>

        <span className="rounded-md border border-border px-2 py-1 text-xs">
          Schema v{event.schema_version}
        </span>

        <span className="text-xs text-muted-foreground">
          {formatDate(event.received_at)}
        </span>
      </button>

      {expanded && (
        < div className="border-t border-border">
          {eventDetailQuery.isPending ? (
            <p className="px-4 pb-4 text-sm text-muted-foreground">
              Loading eventDetails...
            </p>
          ) : eventDetailQuery.isError ? (
            <p role="alert" className="px-4 pb-4 text-sm text-red-400">
              {getApiErrorMessage(eventDetailQuery.error)}
            </p>
          ) : (

            <div className="grid gap-3 bg-background/50 p-4 text-xs sm:grid-cols-2">
              <div>
                <p className="text-muted-foreground">Event ID</p>
                <p className="mt-1 break-all font-mono">{event.event_id}</p>
              </div>

              <div>
                <p className="text-muted-foreground">Topic ID</p>
                <p className="mt-1 break-all font-mono">{event.topic_id}</p>
              </div>

              <div>
                <p className="text-muted-foreground">Topic Path</p>
                <p className="mt-1 break-all font-mono">{event.topic_path}</p>
              </div>

              <div>
                <p className="text-muted-foreground">Schema Version</p>
                <p className="mt-1 font-mono">{event.schema_version}</p>
              </div>

              <div>
                <p className="text-muted-foreground">Received At</p>
                <p className="mt-1 font-mono">
                  {new Date(event.received_at).toLocaleString()}
                </p>
              </div>

              {eventDetailQuery.data.error && (
                <div className="sm:col-span-2">
                  <p className="text-muted-foreground">Error</p>
                  <p className="mt-1 whitespace-pre-wrap break-all font-mono text-destructive">
                    {eventDetailQuery.data.error}
                  </p>
                </div>
              )}

              {eventDetailQuery.data.payload_redacted ? (
                <div className="sm:col-span-2 rounded-md border border-yellow-500/20 bg-yellow-500/5 p-3">
                  <p className="text-sm text-muted-foreground">
                    Payload has been redacted because you don't have permission to view it.
                  </p>
                </div>
              ) : (
                <>
                  {eventDetailQuery.data.payload && (
                    <div className="sm:col-span-2">
                      <p className="text-muted-foreground">Payload (JSON)</p>
                      <pre className="mt-1 max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap break-all">
                        {JSON.stringify(eventDetailQuery.data.payload, null, 2)}
                      </pre>
                    </div>
                  )}

                  {eventDetailQuery.data.raw_payload && (
                    <div className="sm:col-span-2">
                      <p className="text-muted-foreground">Raw Payload</p>
                      <pre className="mt-1 max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap break-all">
                        {eventDetailQuery.data.raw_payload}
                      </pre>
                    </div>
                  )}
                </>
              )}
            </div>

          )}
          <div className="border-t border-border">
            <div className="flex items-center gap-2 px-4 py-4">
              <Send size={15} />
              <h3 className="text-sm font-semibold">Deliveries</h3>
            </div>

            {deliveriesQuery.isPending ? (
              <p className="px-4 pb-4 text-sm text-muted-foreground">
                Loading deliveries...
              </p>
            ) : deliveriesQuery.isError ? (
              <p role="alert" className="px-4 pb-4 text-sm text-red-400">
                {getApiErrorMessage(deliveriesQuery.error)}
              </p>
            ) : deliveriesQuery.data.items.length === 0 ? (
              <p className="px-4 pb-4 text-sm text-muted-foreground">
                No deliveries found.
              </p>
            ) : (
              <div>
                {deliveriesQuery.data.items.map((delivery) => (
                  <DeliveryRow
                    key={delivery.delivery_id}
                    tenantId={tenantId}
                    delivery={delivery}
                    expanded={expandedDeliveryId === delivery.delivery_id}
                    onToggle={() => onToggleDelivery(delivery.delivery_id)}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      )
      }
    </div >
  );
}

interface EventFilterForm {
  topic_id: string;
  topic_path: string;
  from: string;
  to: string;
}

const INITIAL_FILTERS: EventFilterForm = {
  topic_id: "",
  topic_path: "",
  from: "",
  to: "",
};

export function EventsPage({ tenantId }: { tenantId: string }) {
  const [expandedEventId, setExpandedEventId] = useState<string | null>(null);
  const [expandedDeliveryId, setExpandedDeliveryId] = useState<string | null>(
    null,
  );

  const [cursor, setCursor] = useState<string | null>(null);
  const [cursorHistory, setCursorHistory] = useState<(string | null)[]>([
    null,
  ]);

  // Filter state
  const [draftFilters, setDraftFilters] =
    useState<EventFilterForm>(INITIAL_FILTERS);

  const [appliedFilters, setAppliedFilters] = useState<EventFilters>({});

  // Fetch topics for the dropdown
  const topicsQuery = useQuery({
    queryKey: ["tenant-topics", tenantId],
    queryFn: () =>
      listTopics(tenantId, {
        page_no: 1,
        page_size: 100,
      }),
  });

  // Fetch events with filters and cursor pagination
  const eventsQuery = useQuery({
    queryKey: ["tenant-events", tenantId, cursor, appliedFilters],
    queryFn: () =>
      listEvents(tenantId, {
        limit: PAGE_SIZE,
        cursor,
        ...appliedFilters,
      }),
  });

  function applyFilters() {
    const filters: EventFilters = {
      ...(draftFilters.topic_id && {
        topic_id: draftFilters.topic_id,
      }),
      ...(draftFilters.topic_path.trim() && {
        topic_path: draftFilters.topic_path.trim(),
      }),
      ...(draftFilters.from && {
        from: toRFC3339(draftFilters.from),
      }),
      ...(draftFilters.to && {
        to: toRFC3339(draftFilters.to),
      }),
    };

    if (
      filters.from &&
      filters.to &&
      new Date(filters.from) >= new Date(filters.to)
    ) {
      return;
    }

    setAppliedFilters(filters);

    // Reset pagination when filters change
    setCursor(null);
    setCursorHistory([null]);

    setExpandedEventId(null);
    setExpandedDeliveryId(null);
  }

  function clearFilters() {
    setDraftFilters(INITIAL_FILTERS);
    setAppliedFilters({});

    setCursor(null);
    setCursorHistory([null]);

    setExpandedEventId(null);
    setExpandedDeliveryId(null);
  }

  function goNext() {
    const nextCursor = eventsQuery.data?.next_cursor;
    if (!nextCursor) return;

    setCursorHistory((history) => [...history, nextCursor]);
    setCursor(nextCursor);

    setExpandedEventId(null);
    setExpandedDeliveryId(null);
  }

  function goPrevious() {
    if (cursorHistory.length <= 1) return;

    const history = cursorHistory.slice(0, -1);

    setCursorHistory(history);
    setCursor(history[history.length - 1]);

    setExpandedEventId(null);
    setExpandedDeliveryId(null);
  }

  function refresh() {
    void eventsQuery.refetch();
  }

  const topics = topicsQuery.data?.list ?? [];

  return (
    <div className="mx-auto max-w-7xl space-y-6">

      {/* Header */}
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex items-start gap-3">
          <div className="rounded-xl border border-border bg-card p-3">
            <Activity size={22} />
          </div>

          <div>
            <h1 className="text-2xl font-semibold tracking-tight">
              Events
            </h1>

            <p className="mt-1 text-sm text-muted-foreground">
              Inspect tenant events, deliveries, and delivery attempts.
            </p>
          </div>
        </div>

        <button
          type="button"
          onClick={refresh}
          disabled={eventsQuery.isFetching}
          className="inline-flex items-center gap-2 rounded-lg border border-border px-3 py-2 text-sm hover:bg-card disabled:opacity-50"
        >
          <RefreshCw size={15} />
          Refresh
        </button>
      </header>

      {/* Filters */}
      <div className="rounded-xl border border-border bg-card p-4 space-y-4">
        <div className="flex items-center gap-2">
          <Filter size={17} />
          <h3 className="text-sm font-semibold">Filter Events</h3>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            applyFilters();
          }}
          className="space-y-4"
        >
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">

            {/* Topic */}
            <div className="space-y-1.5">
              <label
                htmlFor="event-topic"
                className="text-xs font-medium text-muted-foreground"
              >
                Topic
              </label>

              <select
                id="event-topic"
                value={draftFilters.topic_id}
                onChange={(e) =>
                  setDraftFilters((prev) => ({
                    ...prev,
                    topic_id: e.target.value,
                  }))
                }
                disabled={topicsQuery.isPending || topicsQuery.isError}
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-primary/30 disabled:opacity-50"
              >
                <option value="">
                  {topicsQuery.isPending
                    ? "Loading topics..."
                    : "All topics"}
                </option>

                {topics.map((topic) => (
                  <option
                    key={topic.id}
                    value={topic.id}
                  >
                    {topic.path}
                  </option>
                ))}
              </select>

              {topicsQuery.isError && (
                <p className="text-xs text-destructive">
                  Failed to load topics.
                </p>
              )}
            </div>

            {/* Topic Path */}
            <div className="space-y-1.5">
              <label
                htmlFor="event-topic-path"
                className="text-xs font-medium text-muted-foreground"
              >
                Topic Path
              </label>

              <input
                id="event-topic-path"
                type="text"
                placeholder="e.g. orders.created"
                value={draftFilters.topic_path}
                onChange={(e) =>
                  setDraftFilters((prev) => ({
                    ...prev,
                    topic_path: e.target.value,
                  }))
                }
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-sm outline-none placeholder:text-muted-foreground focus:ring-2 focus:ring-primary/30"
              />
            </div>

            {/* From */}
            <div className="space-y-1.5">
              <label
                htmlFor="event-from"
                className="text-xs font-medium text-muted-foreground"
              >
                From (inclusive)
              </label>

              <input
                id="event-from"
                type="datetime-local"
                value={draftFilters.from}
                onChange={(e) =>
                  setDraftFilters((prev) => ({
                    ...prev,
                    from: e.target.value,
                  }))
                }
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-primary/30"
              />
            </div>

            {/* To */}
            <div className="space-y-1.5">
              <label
                htmlFor="event-to"
                className="text-xs font-medium text-muted-foreground"
              >
                To (exclusive)
              </label>

              <input
                id="event-to"
                type="datetime-local"
                value={draftFilters.to}
                onChange={(e) =>
                  setDraftFilters((prev) => ({
                    ...prev,
                    to: e.target.value,
                  }))
                }
                className="w-full rounded-lg border border-border bg-background px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-primary/30"
              />
            </div>
          </div>

          {/* Filter Actions */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
            <p className="text-xs text-muted-foreground">
              Filter events by topic and received date.
            </p>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={clearFilters}
                disabled={
                  Object.keys(appliedFilters).length === 0 &&
                  Object.values(draftFilters).every((v) => !v)
                }
                className="inline-flex items-center gap-2 rounded-lg border border-border px-3 py-2 text-sm hover:bg-background disabled:opacity-40"
              >
                <RotateCcw size={14} />
                Clear
              </button>

              <button
                type="submit"
                disabled={eventsQuery.isFetching}
                className="inline-flex items-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground hover:opacity-90 disabled:opacity-50"
              >
                <Search size={14} />
                Apply Filters
              </button>
            </div>
          </div>
        </form>
      </div>

      {/* Events */}
      {eventsQuery.isPending ? (
        <p className="py-12 text-center text-sm text-muted-foreground">
          Loading events...
        </p>
      ) : eventsQuery.isError ? (
        <div className="rounded-xl border border-border p-6">
          <p role="alert" className="text-sm text-red-400">
            {getApiErrorMessage(eventsQuery.error)}
          </p>

          <button
            type="button"
            onClick={refresh}
            className="mt-3 text-sm text-primary hover:underline"
          >
            Retry
          </button>
        </div>
      ) : eventsQuery.data.items.length === 0 ? (
        <div className="rounded-xl border border-border p-12 text-center">
          <Activity
            size={28}
            className="mx-auto text-muted-foreground"
          />

          <p className="mt-3 font-medium">No events found</p>

          <p className="mt-1 text-sm text-muted-foreground">
            Try adjusting your filters or clearing them to see more events.
          </p>

          {Object.keys(appliedFilters).length > 0 && (
            <button
              type="button"
              onClick={clearFilters}
              className="mt-4 text-sm text-primary hover:underline"
            >
              Clear filters
            </button>
          )}
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between text-sm text-muted-foreground">
            <span>
              Showing {eventsQuery.data.items.length} events
            </span>

            {eventsQuery.isFetching && <span>Refreshing...</span>}
          </div>

          <div className="space-y-3">
            {eventsQuery.data.items.map((event) => (
              <EventRow
                key={event.event_id}
                tenantId={tenantId}
                event={event}
                expanded={expandedEventId === event.event_id}
                expandedDeliveryId={expandedDeliveryId}
                onToggle={() => {
                  setExpandedEventId((current) =>
                    current === event.event_id ? null : event.event_id,
                  );
                  setExpandedDeliveryId(null);
                }}
                onToggleDelivery={(deliveryId) => {
                  setExpandedDeliveryId((current) =>
                    current === deliveryId ? null : deliveryId,
                  );
                }}
              />
            ))}
          </div>

          {/* Pagination */}
          <div className="flex items-center justify-between border-t border-border pt-4">
            <button
              type="button"
              onClick={goPrevious}
              disabled={
                cursorHistory.length <= 1 || eventsQuery.isFetching
              }
              className="rounded-lg border border-border px-4 py-2 text-sm hover:bg-card disabled:opacity-40"
            >
              Previous
            </button>

            <span className="text-xs text-muted-foreground">
              Page {cursorHistory.length}
            </span>

            <button
              type="button"
              onClick={goNext}
              disabled={
                !eventsQuery.data.next_cursor ||
                eventsQuery.isFetching
              }
              className="rounded-lg border border-border px-4 py-2 text-sm hover:bg-card disabled:opacity-40"
            >
              Next
            </button>
          </div>
        </>
      )}
    </div>
  );
}
