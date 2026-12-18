export interface FeatureView {
  index: number;
  id: number;
  name: string;
  version: number;
  hidden: boolean;
  obsolete: boolean;
  engineering: boolean;
}

export interface DeviceView {
  id: string;
  path: string;
  device_idx: number;
  name: string;
  kind: string;
  bus: string;
  protocol: string;
  has_battery: boolean;
  battery_percent: number;
  battery_level: string;
  charging_status: string;
  external_power: boolean;
  features: FeatureView[];
}

export interface ConflictView {
  pid: number;
  name: string;
}

export interface DashboardPayload {
  daemon_connected: boolean;
  devices: DeviceView[];
  conflicts: ConflictView[];
  inaccessible: string[];
  /** Why keyboards and mice of other brands are missing, or "" when the root helper answers. */
  input_helper_error: string;
  light: LightReading[];
}

/** Light on a solar device, measured by the device itself while it is in use. */
export interface LightReading {
  device_id: string;
  lux: number;
  seconds_ago: number;
}

export interface DpiInfo {
  current: number;
  default_dpi: number;
  min: number;
  max: number;
  step: number;
}

export interface SmartShiftInfo {
  ratchet_mode: boolean;
  auto_disengage: number;
  default_auto_disengage: number;
}

export interface HiResWheelInfo {
  hires: boolean;
  invert: boolean;
}

export interface ThumbWheelInfo {
  divert: boolean;
  invert: boolean;
}

export interface HostInfo {
  num_hosts: number;
  current_host: number;
  /** Missing or empty if the device does not tell what it is paired with. */
  hosts?: { paired: boolean; name: string }[];
}

export interface ControlInfo {
  index: number;
  cid: number;
  task_id: number;
  flags: number;
  f_key: number;
  diverted: boolean;
}

export interface DeviceSettingsSnapshot {
  dpi: DpiInfo | null;
  smart_shift: SmartShiftInfo | null;
  hires_wheel: HiResWheelInfo | null;
  thumb_wheel: ThumbWheelInfo | null;
  /** true: the top row gives media keys, and F1–F12 need fn. This is the factory default. */
  fn_inverted: boolean | null;
  host_info: HostInfo | null;
  os_platform: number | null;
  controls: ControlInfo[];
}

export interface GestureMappings {
  tap?: RemapAction | null;
  up?: RemapAction | null;
  down?: RemapAction | null;
  left?: RemapAction | null;
  right?: RemapAction | null;
}

export type RemapAction =
  | { type: "default" }
  | { type: "key_combo"; keys: string[] }
  | { type: "command"; cmd: string };

export interface AppProfileRule {
  app_match: string;
  settings: {
    dpi?: number | null;
    fn_inverted?: boolean | null;
  };
}

export interface DeviceProfile {
  device_name: string;
  default_settings: {
    dpi?: number | null;
    fn_inverted?: boolean | null;
    remaps: Record<number, RemapAction>;
    gestures?: GestureMappings;
  };
  app_rules: AppProfileRule[];
}

export interface InstalledApp {
  name: string;
  app_match: string;
}

/** Which apps per-app rules can see. */
export type AppDetection = "all" | "needs_login" | "gnome_x11_only" | "extensions_off" | "x11_only";

export interface BatteryPoint {
  /** Seconds since 1970. */
  time: number;
  /** null while some devices charge. */
  percent: number | null;
  charging: boolean;
  lux: number | null;
}

export interface BatteryHistoryData {
  points: BatteryPoint[];
  /** Missing when there is too little history to say something sensible. */
  trend: { per_day: number; days_left: number } | null;
}
