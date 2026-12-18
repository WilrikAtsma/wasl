import {
  Bluetooth,
  Gamepad2,
  Headphones,
  Keyboard,
  Mouse,
  Smartphone,
  Speaker,
  Tablet,
  Watch,
  type LucideIcon,
} from "lucide-react";
import type { DeviceView } from "../types";
import { isBatteryOnly } from "./Battery";

/** By the kinds the daemon reports for devices of other brands. */
const ICONS: Record<string, LucideIcon> = {
  Mouse,
  Headset: Headphones,
  Headphones,
  Speaker,
  Phone: Smartphone,
  Tablet,
  "Game controller": Gamepad2,
  Watch,
};

export function DeviceIcon({ device, className }: { device: DeviceView; className: string }) {
  const Icon = device.kind.toLowerCase().includes("keyboard")
    ? Keyboard
    : (ICONS[device.kind] ?? (isBatteryOnly(device) ? Bluetooth : Mouse));
  return <Icon className={className} />;
}
