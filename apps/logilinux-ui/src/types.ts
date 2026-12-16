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

export interface SolarTelemetry {
  light_level: number;
}

export interface HostInfo {
  num_hosts: number;
  current_host: number;
}

export interface ControlInfo {
  index: number;
  cid: number;
  task_id: number;
  flags: number;
  diverted: boolean;
}

export interface DeviceSettingsSnapshot {
  dpi: DpiInfo | null;
  smart_shift: SmartShiftInfo | null;
  hires_wheel: HiResWheelInfo | null;
  thumb_wheel: ThumbWheelInfo | null;
  solar: SolarTelemetry | null;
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
