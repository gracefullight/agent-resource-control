import type { VendorRecord } from "@/bridge/plugins.generated";
import {
  pluginsCatalogueMessages as m,
  osText,
} from "@/plugins/plugins-catalogue-messages";

// Lane C (VND-011 item 1): the descriptor's catalogue information when the
// daemon served it: name (the card heading), summary, the OS the vendor
// documents kept apart from the OS ARC has tested, the permission
// description and the call to action. ARC's install command is shown as
// text to run, never as a button: the Plugins view installs nothing.
export function PluginsCatalogueInfo({ record }: { record: VendorRecord }) {
  const info = record.descriptor.info;
  if (!info) return null;
  const id = `plugin-info-${record.descriptor.vendor_id}`;
  const rows: [string, string][] = [
    [m.summary, info.summary],
    [m.vendorOs, osText(info.vendor_os, m.vendorOsEmpty)],
    [m.arcTestedOs, osText(info.arc_tested_os, m.arcTestedOsEmpty)],
    [m.permissions, info.permission_description],
  ];
  return (
    <section aria-labelledby={id} className="mt-3">
      <h5 id={id} className="text-sm font-medium">
        {m.heading}
      </h5>
      <dl className="mt-2 grid gap-3 sm:grid-cols-2">
        {rows.map(([label, value]) => (
          <div key={label}>
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="break-words">{value}</dd>
          </div>
        ))}
        <div>
          <dt className="text-sm text-muted-foreground">{m.nextStep}</dt>
          <dd className="break-words">
            {info.call_to_action.kind === "install_command" ? (
              <code className="font-mono text-sm">
                {info.call_to_action.text}
              </code>
            ) : (
              info.call_to_action.text
            )}
          </dd>
        </div>
      </dl>
    </section>
  );
}
