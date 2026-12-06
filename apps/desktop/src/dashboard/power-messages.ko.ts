import type { powerMessagesEn } from "@/dashboard/power-messages";
import type { Widen } from "@/locale/localized-catalog";

export const powerMessagesKo: Widen<typeof powerMessagesEn> = {
  label: "전원",
  source: { ac: "전원 어댑터 사용 중", battery: "배터리 사용 중" },
  battery: "배터리 {percent}%",
  reason: {
    on_battery: "배터리 사용 중: ARC가 병렬 작업 수를 늘리지 않고 유지합니다.",
    low_power_mode: "저전력 모드: ARC가 병렬 작업 수를 늘리지 않고 유지합니다.",
    thermal_serious:
      "발열이 높음: Mac이 식을 때까지 ARC가 병렬 작업 수를 늘리지 않고 유지합니다.",
  },
  normal: "ARC가 학습에 따라 병렬 작업 수를 조정할 수 있습니다.",
};
