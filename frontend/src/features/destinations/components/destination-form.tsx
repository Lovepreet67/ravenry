import { useEffect, useState, type ReactNode } from "react";
import { z } from "zod";
import {
  useForm,
  type FieldValues,
  type Path,
  type PathValue,
  type UseFormRegister,
  type UseFormSetValue,
} from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";

import {
  createDestinationSchema,
  updateDestinationSchema,
  type CreateDestinationFormValues,
  type UpdateDestinationFormValues,
} from "@/features/destinations/schemas";

interface CommonProps {
  isSubmitting: boolean;
  serverError: string | null;
}

interface CreateProps extends CommonProps {
  mode: "create";
  onSubmit: (values: CreateDestinationFormValues) => Promise<void>;
}

interface EditProps extends CommonProps {
  mode: "edit";
  initialValues: UpdateDestinationFormValues;
  onSubmit: (values: UpdateDestinationFormValues) => Promise<void>;
}

type Props = CreateProps | EditProps;

interface HeaderRow {
  id: string;
  key: string;
  value: string;
}

const inputClass =
  "w-full rounded-lg border border-border bg-background px-3 py-2.5 text-sm outline-none focus:border-primary";

function FieldError({ message }: { message?: string }) {
  if (!message) return null;

  return <p className="text-sm text-red-400">{message}</p>;
}

function toRows(headers: Record<string, string> = {}): HeaderRow[] {
  return Object.entries(headers).map(([key, value], index) => ({
    id: `init-${index}-${key}`,
    key,
    value,
  }));
}

function toRecord(rows: HeaderRow[]): Record<string, string> {
  const record: Record<string, string> = {};
  for (const row of rows) {
    const trimmedKey = row.key.trim();
    if (!trimmedKey) continue;
    record[trimmedKey] = row.value;
  }
  return record;
}

interface HeadersEditorProps<TFormValues extends FieldValues> {
  initialHeaders?: Record<string, string>;
  register: UseFormRegister<TFormValues>;
  setValue: UseFormSetValue<TFormValues>;
  errorMessage?: string;
}

function HeadersEditor<TFormValues extends FieldValues>({
  initialHeaders,
  register,
  setValue,
  errorMessage,
}: HeadersEditorProps<TFormValues>) {
  const [rows, setRows] = useState<HeaderRow[]>(() => toRows(initialHeaders));
  const [nextId, setNextId] = useState<number>(
    () => Object.keys(initialHeaders ?? {}).length + 1
  );

  const headersPath = "headers" as Path<TFormValues>;

  useEffect(() => {
    register(headersPath);
  }, [register, headersPath]);

  // Initialize rows from initialHeaders once. Do not resync them on every
  // parent render: doing so can restore headers that the user just removed.

  function commitRows(updatedRows: HeaderRow[]) {
    console.log(updatedRows);
    setRows(updatedRows);
    setValue(
      headersPath,
      toRecord(updatedRows) as PathValue<TFormValues, Path<TFormValues>>,
      { shouldDirty: true, shouldTouch: true, shouldValidate: true }
    );
  }

  function handleAddRow() {
    commitRows([...rows, { id: `row-${nextId}`, key: "", value: "" }]);
    setNextId((prev) => prev + 1);
  }

  function handleRowChange(
    id: string,
    field: "key" | "value",
    nextValue: string
  ) {
    const updatedRows = rows.map((row) =>
      row.id === id ? { ...row, [field]: nextValue } : row
    );
    commitRows(updatedRows);
  }

  function handleRemoveRow(id: string) {
    console.log("removing id");
    commitRows(rows.filter((row) => row.id !== id));
  }

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <label className="text-sm font-medium">Custom Headers</label>
        <button
          type="button"
          onClick={handleAddRow}
          className="rounded-md border border-border px-2.5 py-1 text-xs font-medium hover:bg-muted"
        >
          + Add header
        </button>
      </div>

      {rows.length === 0 ? (
        <p className="text-xs text-muted-foreground">
          No custom headers configured. Defaults to an empty object.
        </p>
      ) : (
        <div className="space-y-2">
          {rows.map((row) => (
            <div key={row.id} className="flex items-center gap-2">
              <input
                type="text"
                value={row.key}
                onChange={(e) => handleRowChange(row.id, "key", e.target.value)}
                placeholder="Header name (e.g. Authorization)"
                className={inputClass}
              />
              <input
                type="text"
                value={row.value}
                onChange={(e) =>
                  handleRowChange(row.id, "value", e.target.value)
                }
                placeholder="Header value"
                className={inputClass}
              />
              <button
                type="button"
                onClick={() => handleRemoveRow(row.id)}
                className="rounded-lg border border-border px-3 py-2.5 text-xs text-red-400 hover:bg-muted"
                aria-label="Remove header"
              >
                Remove
              </button>
            </div>
          ))}
        </div>
      )}

      <FieldError message={errorMessage} />
    </div>
  );
}

interface AdvancedOptionsSectionProps {
  hasErrors?: boolean;
  children: ReactNode;
}

function AdvancedOptionsSection({
  hasErrors = false,
  children,
}: AdvancedOptionsSectionProps) {
  // Collapsed by default unless validation errors exist inside advanced fields
  const [isOpen, setIsOpen] = useState<boolean>(false);

  useEffect(() => {
    if (hasErrors) {
      setIsOpen(true);
    }
  }, [hasErrors]);

  return (
    <div className="rounded-lg border border-border">
      <button
        type="button"
        aria-expanded={isOpen}
        onClick={() => setIsOpen((prev) => !prev)}
        className="flex w-full items-center justify-between px-4 py-3 text-left text-sm font-medium hover:bg-muted/50"
      >
        <span>
          Advanced Options{" "}
          <span className="text-xs font-normal text-muted-foreground">
            (Concurrency &amp; Circuit Breaker)
          </span>
        </span>
        <span className="text-xs text-muted-foreground">
          {isOpen ? "Hide" : "Show"}
        </span>
      </button>

      {isOpen && (
        <div className="space-y-4 border-t border-border p-4">{children}</div>
      )}
    </div>
  );
}

interface AdvancedFieldsProps<TFormValues extends FieldValues> {
  register: UseFormRegister<TFormValues>;
  errors: {
    max_parallel_requests?: { message?: string };
    cb_failure_threshold?: { message?: string };
    cb_open_duration_ms?: { message?: string };
    cb_half_open_max_requests?: { message?: string };
  };
}

function AdvancedFields<TFormValues extends FieldValues>({
  register,
  errors,
}: AdvancedFieldsProps<TFormValues>) {
  return (
    <>
      <div className="space-y-2">
        <label htmlFor="max_parallel_requests" className="text-sm font-medium">
          Max Parallel Requests
        </label>
        <input
          id="max_parallel_requests"
          type="number"
          min={1}
          {...register("max_parallel_requests" as Path<TFormValues>)}
          className={inputClass}
        />
        <FieldError message={errors.max_parallel_requests?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="cb_failure_threshold" className="text-sm font-medium">
          Circuit Breaker Failure Threshold
        </label>
        <input
          id="cb_failure_threshold"
          type="number"
          min={1}
          {...register("cb_failure_threshold" as Path<TFormValues>)}
          className={inputClass}
        />
        <FieldError message={errors.cb_failure_threshold?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="cb_open_duration_ms" className="text-sm font-medium">
          Circuit Breaker Open Duration (ms)
        </label>
        <input
          id="cb_open_duration_ms"
          type="number"
          min={1}
          {...register("cb_open_duration_ms" as Path<TFormValues>)}
          className={inputClass}
        />
        <FieldError message={errors.cb_open_duration_ms?.message} />
      </div>

      <div className="space-y-2">
        <label
          htmlFor="cb_half_open_max_requests"
          className="text-sm font-medium"
        >
          Circuit Breaker Half-Open Max Requests
        </label>
        <input
          id="cb_half_open_max_requests"
          type="number"
          min={1}
          {...register("cb_half_open_max_requests" as Path<TFormValues>)}
          className={inputClass}
        />
        <FieldError message={errors.cb_half_open_max_requests?.message} />
      </div>
    </>
  );
}

export function DestinationForm(props: Props) {
  if (props.mode === "create") {
    return <CreateForm {...props} />;
  }

  return <EditForm {...props} />;
}

function CreateForm({ onSubmit, isSubmitting, serverError }: CreateProps) {
  const {
    register,
    handleSubmit,
    setValue,
    formState: { errors },
  } = useForm<
    z.input<typeof createDestinationSchema>,
    unknown,
    CreateDestinationFormValues
  >({
    resolver: zodResolver(createDestinationSchema),
    defaultValues: {
      name: "",
      description: "",
      kind: "http",
      destination_url: "",
      delivery_timeout_seconds: 30,
      retry_delay_ms: 200,
      max_attempts: 2,
      headers: {},
      max_parallel_requests: 10,
      cb_failure_threshold: 5,
      cb_open_duration_ms: 30000,
      cb_half_open_max_requests: 2,
    },
  });

  const hasAdvancedErrors = Boolean(
    errors.max_parallel_requests ||
    errors.cb_failure_threshold ||
    errors.cb_open_duration_ms ||
    errors.cb_half_open_max_requests
  );

  return (
    <form onSubmit={handleSubmit(onSubmit)} className="space-y-5" noValidate>
      <div className="space-y-2">
        <label htmlFor="name" className="text-sm font-medium">
          Name
        </label>
        <input id="name" {...register("name")} className={inputClass} />
        <FieldError message={errors.name?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="description" className="text-sm font-medium">
          Description <span className="text-muted-foreground">(optional)</span>
        </label>
        <textarea
          id="description"
          {...register("description")}
          rows={3}
          className={inputClass}
        />
        <FieldError message={errors.description?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="kind" className="text-sm font-medium">
          Type
        </label>
        <select id="kind" {...register("kind")} className={inputClass}>
          <option value="http">HTTP</option>
        </select>
      </div>

      <div className="space-y-2">
        <label htmlFor="destination_url" className="text-sm font-medium">
          Destination URL
        </label>
        <input
          id="destination_url"
          type="url"
          {...register("destination_url")}
          placeholder="https://example.com/webhook"
          className={inputClass}
        />
        <FieldError message={errors.destination_url?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="max_attempts" className="text-sm font-medium">
          Max Attempts
        </label>
        <input
          id="max_attempts"
          type="number"
          min={1}
          {...register("max_attempts")}
          className={inputClass}
        />
        <FieldError message={errors.max_attempts?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="retry_delay_ms" className="text-sm font-medium">
          Retry Delay (milliseconds)
        </label>
        <input
          id="retry_delay_ms"
          type="number"
          {...register("retry_delay_ms")}
          className={inputClass}
        />
        <FieldError message={errors.retry_delay_ms?.message} />
      </div>

      <div className="space-y-2">
        <label
          htmlFor="delivery_timeout_seconds"
          className="text-sm font-medium"
        >
          Delivery timeout (seconds)
        </label>
        <input
          id="delivery_timeout_seconds"
          type="number"
          min={1}
          {...register("delivery_timeout_seconds")}
          className={inputClass}
        />
        <FieldError message={errors.delivery_timeout_seconds?.message} />
      </div>

      <HeadersEditor
        initialHeaders={{}}
        register={register}
        setValue={setValue}
        errorMessage={errors.headers?.message as string | undefined}
      />

      <AdvancedOptionsSection hasErrors={hasAdvancedErrors}>
        <AdvancedFields register={register} errors={errors} />
      </AdvancedOptionsSection>

      {serverError && (
        <p role="alert" className="text-sm text-red-400">
          {serverError}
        </p>
      )}

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={isSubmitting}
          className="rounded-lg bg-primary px-4 py-2.5 text-sm font-semibold text-background disabled:opacity-50"
        >
          {isSubmitting ? "Creating..." : "Create destination"}
        </button>
      </div>
    </form>
  );
}

function EditForm({
  initialValues,
  onSubmit,
  isSubmitting,
  serverError,
}: EditProps) {
  const {
    register,
    handleSubmit,
    setValue,
    formState: { errors },
  } = useForm<
    z.input<typeof updateDestinationSchema>,
    unknown,
    UpdateDestinationFormValues
  >({
    resolver: zodResolver(updateDestinationSchema),
    defaultValues: {
      ...initialValues,
      headers: initialValues.headers ?? {},
    },
  });

  const hasAdvancedErrors = Boolean(
    errors.max_parallel_requests ||
    errors.cb_failure_threshold ||
    errors.cb_open_duration_ms ||
    errors.cb_half_open_max_requests
  );

  return (
    <form onSubmit={handleSubmit(onSubmit)} className="space-y-5" noValidate>
      <div className="space-y-2">
        <label htmlFor="name" className="text-sm font-medium">
          Name
        </label>
        <input id="name" {...register("name")} className={inputClass} />
        <FieldError message={errors.name?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="kind" className="text-sm font-medium">
          Type
        </label>
        <select id="kind" {...register("kind")} className={inputClass}>
          <option value="http">HTTP</option>
        </select>
      </div>

      <div className="space-y-2">
        <label htmlFor="destination_url" className="text-sm font-medium">
          Destination URL
        </label>
        <input
          id="destination_url"
          type="url"
          {...register("destination_url")}
          className={inputClass}
        />
        <FieldError message={errors.destination_url?.message} />
      </div>

      <div className="space-y-2">
        <label
          htmlFor="delivery_timeout_seconds"
          className="text-sm font-medium"
        >
          Delivery timeout (seconds)
        </label>
        <input
          id="delivery_timeout_seconds"
          type="number"
          min={1}
          {...register("delivery_timeout_seconds")}
          className={inputClass}
        />
        <FieldError message={errors.delivery_timeout_seconds?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="max_attempts" className="text-sm font-medium">
          Max Attempts
        </label>
        <input
          id="max_attempts"
          type="number"
          min={1}
          {...register("max_attempts")}
          className={inputClass}
        />
        <FieldError message={errors.max_attempts?.message} />
      </div>

      <div className="space-y-2">
        <label htmlFor="retry_delay_ms" className="text-sm font-medium">
          Retry Delay (milliseconds)
        </label>
        <input
          id="retry_delay_ms"
          type="number"
          {...register("retry_delay_ms")}
          className={inputClass}
        />
        <FieldError message={errors.retry_delay_ms?.message} />
      </div>

      <HeadersEditor
        initialHeaders={initialValues.headers}
        register={register}
        setValue={setValue}
        errorMessage={errors.headers?.message as string | undefined}
      />

      <AdvancedOptionsSection hasErrors={hasAdvancedErrors}>
        <AdvancedFields register={register} errors={errors} />
      </AdvancedOptionsSection>

      <label className="flex items-center gap-3 text-sm">
        <input
          type="checkbox"
          {...register("is_active")}
          className="size-4 accent-primary"
        />
        Destination is active
      </label>

      {serverError && (
        <p role="alert" className="text-sm text-red-400">
          {serverError}
        </p>
      )}

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={isSubmitting}
          className="rounded-lg bg-primary px-4 py-2.5 text-sm font-semibold text-background disabled:opacity-50"
        >
          {isSubmitting ? "Saving..." : "Save changes"}
        </button>
      </div>
    </form>
  );
}