import type { meterMeasurementMessagesEn } from "@/dashboard/meter-measurement-messages";
import type { Widen } from "@/locale/localized-catalog";

export const meterMeasurementMessagesKo: Widen<
  typeof meterMeasurementMessagesEn
> = {
  status: "측정 일시 중지됨",
  paused:
    "측정이 일시 중지되었습니다. 이전 데이터는 유지됩니다. 다시 시작하려면 설정에서 에이전트 사용량 측정을 켜세요.",
  pausedAt: "일시 중지 시각",
};
