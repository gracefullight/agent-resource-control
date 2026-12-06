import { ArrowsClockwiseIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import type {
  Detection,
  Observation,
  PluginCatalogueReport,
  VendorRecord,
} from "@/bridge/plugins.generated";
import type { DesktopClient, Received } from "@/bridge/types";
import { RecordedTime, type TimeFormat } from "@/components/recorded-time";
import { Button } from "@/components/ui/button";
import { message } from "@/desktop-messages";
import { PluginsCatalogueInfo } from "@/plugins/plugins-catalogue-info";
import {
  PluginsInstallRoutes,
  routeSummary,
} from "@/plugins/plugins-install-routes";
import {
  capabilityLabels,
  pluginsMessages as m,
  modeLabels,
  scopeLabels,
  statusLabels,
  unavailableLabels,
} from "@/plugins/plugins-messages";
import {
  isDiscovered,
  PluginsReadState,
  pathGrade,
} from "@/plugins/plugins-read-state";
import {
  isSwitchable,
  PluginsSwitchState,
} from "@/plugins/plugins-switch-state";
import { PluginsVendorSwitch } from "@/plugins/plugins-vendor-switch";

function detectionText(d: Detection): string {
  const scope = scopeLabels[d.scope];
  if (d.state === "not_installed") return message(m.notInstalled, { scope });
  if (d.state === "installed")
    return message(m.installed, {
      scope,
      version: d.version,
      location: d.location,
    });
  return message(m.detectionUnavailable, {
    scope,
    reason: unavailableLabels[d.reason],
  });
}

function observed<T>(value: Observation<T>, show: (v: T) => string): string {
  return value.availability === "observed"
    ? show(value.value)
    : message(m.unavailable, { reason: value.reason });
}
const flag = (value: boolean) => (value ? m.yes : m.no);

function Field({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="break-words font-medium">{value}</dd>
    </div>
  );
}

// The per-vendor switch's inputs, shared by every card.
interface SwitchContext {
  switches: PluginsSwitchState;
  catalogue: Received<PluginCatalogueReport> | null;
  reachable: boolean;
  onChange(record: VendorRecord, enabled: boolean): void;
}

function Vendor({
  record,
  control,
}: {
  record: VendorRecord;
  control: SwitchContext;
}) {
  const d = record.descriptor;
  const id = `plugin-${d.vendor_id}`;
  const range = d.supported_host_versions;
  const link = d.marketplace_link;
  return (
    <article
      aria-labelledby={id}
      className="rounded-md border border-border p-4"
    >
      <h4 id={id} className="font-medium">
        {d.display_name}
      </h4>
      <p className="mt-1 text-sm">
        {m.coverage}:{" "}
        {message(m.vendorStatus, {
          mode: modeLabels[record.mode],
          reason: record.mode_reason,
        })}
      </p>
      <ul aria-label={m.install} className="mt-2 text-sm">
        {record.detections.length === 0 && <li>{m.noLocation}</li>}
        {record.detections.map((detection) => (
          <li key={detection.scope}>{detectionText(detection)}</li>
        ))}
      </ul>
      <PluginsVendorSwitch
        record={record}
        switches={control.switches}
        catalogue={control.catalogue}
        reachable={control.reachable}
        onChange={(enabled) => control.onChange(record, enabled)}
      />
      <PluginsCatalogueInfo record={record} />
      <PluginsInstallRoutes record={record} />
      <dl className="mt-3 grid gap-3 sm:grid-cols-2">
        {!isSwitchable(d.vendor_id) && (
          <Field label={m.enabled} value={observed(record.enabled, flag)} />
        )}
        <Field label={m.connected} value={observed(record.connected, flag)} />
        <Field
          label={m.localHook}
          value={observed(record.local_hook_supported, flag)}
        />
        <Field
          label={m.marketplace}
          value={
            link
              ? message(m.marketplaceSource, {
                  url: link.url,
                  source: link.source,
                })
              : (routeSummary(d.install_routes) ?? m.notObserved)
          }
        />
        <Field
          label={m.adapterVersion}
          value={d.adapter_version ?? m.notObserved}
        />
        <Field
          label={m.policyCoverage}
          value={observed(record.policy_coverage, (v) => v)}
        />
        <Field
          label={m.testedVersions}
          value={
            !range
              ? m.notObserved
              : range.minimum === range.maximum
                ? range.minimum
                : message(m.testedRange, range)
          }
        />
      </dl>
      {d.capabilities.length > 0 && (
        <ul aria-label={m.capabilities} className="mt-3 text-sm">
          {d.capabilities.map((c) => (
            <li key={c.name}>
              {capabilityLabels[c.name]} · {statusLabels[c.status]}{" "}
              <span className="text-xs text-muted-foreground">
                ({c.status})
              </span>
            </li>
          ))}
        </ul>
      )}
      <ul aria-label={m.eventPaths} className="mt-3 text-sm">
        {d.event_paths.map((e) => (
          <li key={e.event}>
            {e.event}: {pathGrade(e.enforcement, record.mode)}
          </li>
        ))}
      </ul>
    </article>
  );
}

function Group({
  id,
  heading,
  records,
  control,
}: {
  id: string;
  heading: string;
  records: VendorRecord[];
  control: SwitchContext;
}) {
  return (
    <section aria-labelledby={id} className="mt-5">
      <h3 id={id} className="font-medium">
        {message(heading, { count: records.length })}
      </h3>
      {records.length === 0 ? (
        <p className="mt-1 text-sm">{m.none}</p>
      ) : (
        <div className="mt-2 grid gap-3">
          {records.map((record) => (
            <Vendor
              key={record.descriptor.vendor_id}
              record={record}
              control={control}
            />
          ))}
        </div>
      )}
    </section>
  );
}

interface PluginsViewProps extends TimeFormat {
  client: DesktopClient;
  // The destination is shown; each transition to shown reads once.
  open: boolean;
}

// The Plugins destination (SRS §15.8; VND-001, VND-004, AT-PLG-04, VND-014).
// It reads the daemon's catalogue on open, on explicit Refresh and after a
// switch change whose outcome is unknown, never on the Dashboard's polling
// cadence. It offers no install action; each vendor ARC installs into has
// one switch-only control (ADR-004) that pauses or resumes ARC's handling.
export function PluginsView({ client, open, ...format }: PluginsViewProps) {
  const [state] = useState(() => new PluginsReadState());
  const [section, setSection] = useState(state.section);
  const [, setSwitchVersion] = useState(0);
  const mounted = useRef(false);
  const publish = () => {
    if (mounted.current) setSection(state.section);
  };
  const [switches] = useState(
    () =>
      new PluginsSwitchState(
        () => {
          if (mounted.current) setSwitchVersion((v) => v + 1);
        },
        () => void state.read(client, publish),
      ),
  );
  // biome-ignore lint/correctness/useExhaustiveDependencies: read only when the destination opens
  useEffect(() => {
    mounted.current = true;
    if (open) void state.read(client, publish);
    return () => {
      mounted.current = false;
      state.retire();
    };
  }, [open, client, state]);

  const value = section.value;
  const vendors = value?.data.vendors ?? [];
  const control: SwitchContext = {
    switches,
    catalogue: value,
    reachable: !section.error,
    onChange: (record, enabled) => {
      const vendor = record.descriptor.vendor_id;
      if (value && isSwitchable(vendor))
        void switches.request(client, vendor, enabled, value.received_at_ms);
    },
  };
  return (
    <section aria-labelledby="plugins-heading" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="plugins-heading" className="text-lg font-semibold">
          {m.title}
        </h2>
        <Button
          variant="outline"
          className="h-auto min-h-9 max-w-full whitespace-normal"
          disabled={section.loading}
          onClick={() => void state.read(client, publish)}
        >
          <ArrowsClockwiseIcon aria-hidden="true" />
          {m.refresh}
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">{m.help}</p>
      <div role="status" className="text-sm">
        {section.loading && <p>{m.checking}</p>}
        {section.error && (
          <p>
            {section.error.code === "unsupported" ? m.unsupported : m.failed}
            {value ? ` · ${m.stale}` : ""}
          </p>
        )}
      </div>
      <div className="text-sm">
        {m.lastChecked}:{" "}
        {value ? (
          <RecordedTime
            label={m.lastChecked}
            milliseconds={value.received_at_ms}
            {...format}
          />
        ) : (
          <span>{m.neverChecked}</span>
        )}
      </div>
      {value && (
        <>
          <Group
            id="plugins-discovered"
            heading={m.discovered}
            records={vendors.filter(isDiscovered)}
            control={control}
          />
          <Group
            id="plugins-not-discovered"
            heading={m.notDiscovered}
            records={vendors.filter((record) => !isDiscovered(record))}
            control={control}
          />
        </>
      )}
    </section>
  );
}
