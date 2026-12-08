// Switch catalogue Lane B: whether usage measurement (meter.enabled) is
// recording or paused, read through the registered meter_measurement
// command (switchCatalogueClient.measurement). Re-read whenever a new Meter
// sample is received, so turning measurement back on shows values again on
// the next sample. A failed or unsupported read leaves the view as it was
// (never a guessed pause); a late reply after unmount is dropped.
import { useEffect, useState } from "react";
import type { MeterMeasurement } from "@/bridge/switch-catalogue.types";
import {
  type SwitchCatalogueClient,
  switchCatalogueClient,
} from "@/bridge/switch-catalogue-client";

export type MeterMeasurementReader = Pick<SwitchCatalogueClient, "measurement">;

export function useMeterMeasurement(
  reader: MeterMeasurementReader | null = switchCatalogueClient,
  refreshKey: number | null = null,
): MeterMeasurement | null {
  const [state, setState] = useState<MeterMeasurement | null>(null);
  useEffect(() => {
    // `refreshKey` only schedules a re-read; each sample re-reads once.
    void refreshKey;
    if (!reader) return;
    let current = true;
    reader.measurement().then(
      (reply) => {
        if (current) setState(reply.data);
      },
      () => {},
    );
    return () => {
      current = false;
    };
  }, [reader, refreshKey]);
  return state;
}

// Paused only on a committed, valid OFF reply.
export function measurementPaused(
  measurement: MeterMeasurement | null,
): measurement is MeterMeasurement & { enabled: false } {
  return measurement !== null && !measurement.enabled;
}
