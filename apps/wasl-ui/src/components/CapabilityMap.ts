import type { FeatureView } from "../types";
import type { Lang } from "../i18n";

export interface CapabilityRow {
  key: string;
  title: string;
  subtitle: string;
  controlType: "live" | "slider" | "toggle" | "picker" | "remap";
  stateLabel: string;
  availableNow: boolean;
}

interface LocalizedDef {
  en: { title: string; subtitle: string; stateLabel: string };
  ar: { title: string; subtitle: string; stateLabel: string };
  controlType: CapabilityRow["controlType"];
  availableNow: boolean;
}

const FEATURE_ROWS: Record<number, LocalizedDef> = {
  0x1004: {
    en: {
      title: "Battery & Power Telemetry",
      subtitle: "Live charge percentage, battery health, and power source",
      stateLabel: "Active",
    },
    ar: {
      title: "البطارية والطاقة",
      subtitle: "عرض نسبة الشحن، حالة البطارية، ومصدر الطاقة مباشرة",
      stateLabel: "مفعّل",
    },
    controlType: "live",
    availableNow: true,
  },
  0x1000: {
    en: {
      title: "Battery Level Monitoring",
      subtitle: "Live charge percentage and discharging status",
      stateLabel: "Active",
    },
    ar: {
      title: "مراقبة مستوى البطارية",
      subtitle: "متابعة نسبة الشحن وحالة البطارية مباشرة",
      stateLabel: "مفعّل",
    },
    controlType: "live",
    availableNow: true,
  },
  0x4303: {
    en: {
      title: "Solar Energy Harvesting",
      subtitle: "Ambient light charging strip detected on this keyboard",
      stateLabel: "Detected",
    },
    ar: {
      title: "الشحن بالطاقة الشمسية",
      subtitle: "شريط شحن ضوئي مدمج في لوحة المفاتيح",
      stateLabel: "مدعوم",
    },
    controlType: "live",
    availableNow: true,
  },
  0x4301: {
    en: {
      title: "Solar Light Meter",
      subtitle: "Ambient lux level and solar charging telemetry",
      stateLabel: "Detected",
    },
    ar: {
      title: "مقياس الإضاءة الشمسية",
      subtitle: "قياس شدة الإضاءة المحيطة ومعدل الشحن الضوئي",
      stateLabel: "مدعوم",
    },
    controlType: "live",
    availableNow: true,
  },
  0x2201: {
    en: {
      title: "Tracking Speed (DPI)",
      subtitle: "Adjust optical sensor sensitivity",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "سرعة التتبّع (DPI)",
      subtitle: "ضبط حساسية المؤشر وسرعة الاستجابة",
      stateLabel: "للقراءة فقط",
    },
    controlType: "slider",
    availableNow: false,
  },
  0x2202: {
    en: {
      title: "Tracking Speed (Extended DPI)",
      subtitle: "Independent X/Y optical sensitivity",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "سرعة التتبّع المتقدمة",
      subtitle: "ضبط الحساسية الأفقية والعمودية بشكل مستقل",
      stateLabel: "للقراءة فقط",
    },
    controlType: "slider",
    availableNow: false,
  },
  0x2110: {
    en: {
      title: "SmartShift Scroll Wheel",
      subtitle: "Automatically switch between ratchet and free-spin",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "التمرير الذكي (SmartShift)",
      subtitle: "التبديل التلقائي بين التمرير الدقيق والسريع",
      stateLabel: "للقراءة فقط",
    },
    controlType: "toggle",
    availableNow: false,
  },
  0x2111: {
    en: {
      title: "SmartShift Wheel (Gen 2)",
      subtitle: "Adaptive wheel torque and free-spin threshold",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "التمرير الذكي (الجيل الثاني)",
      subtitle: "ضبط مقاومة العجلة وحد الانتقال للتمرير الحر",
      stateLabel: "للقراءة فقط",
    },
    controlType: "toggle",
    availableNow: false,
  },
  0x2121: {
    en: {
      title: "Smooth Scrolling",
      subtitle: "High-resolution scroll wheel & natural direction",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "التمرير السلس",
      subtitle: "تمرير عالي الدقة مع خيار عكس الاتجاه",
      stateLabel: "للقراءة فقط",
    },
    controlType: "toggle",
    availableNow: false,
  },
  0x2150: {
    en: {
      title: "Horizontal Thumb Wheel",
      subtitle: "Side wheel sensitivity and scroll direction",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "عجلة الإبهام الجانبية",
      subtitle: "تخصيص سرعة واتجاه التمرير الأفقي",
      stateLabel: "للقراءة فقط",
    },
    controlType: "slider",
    availableNow: false,
  },
  0x1B04: {
    en: {
      title: "Button & Key Customization",
      subtitle: "Remap buttons and special keys to shortcuts or actions",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "تخصيص الأزرار والمفاتيح",
      subtitle: "إعادة تعيين الأزرار للاختصارات والأوامر",
      stateLabel: "للقراءة فقط",
    },
    controlType: "remap",
    availableNow: false,
  },
  0x1814: {
    en: {
      title: "Easy-Switch Channels",
      subtitle: "Switch between paired computers (Channels 1–3)",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "التبديل السريع (Easy-Switch)",
      subtitle: "التنقل بين الأجهزة المقترنة (١ – ٣)",
      stateLabel: "للقراءة فقط",
    },
    controlType: "picker",
    availableNow: false,
  },
  0x40A3: {
    en: {
      title: "Use F1–F12 as Standard Function Keys",
      subtitle: "Swap media keys and standard function keys",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "استخدام F1–F12 كمفاتيح وظائف قياسية",
      subtitle: "التبديل بين اختصارات الوسائط ومفاتيح الوظائف",
      stateLabel: "للقراءة فقط",
    },
    controlType: "toggle",
    availableNow: false,
  },
  0x40A2: {
    en: {
      title: "Fn-Key Lock",
      subtitle: "Lock primary function key mode",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "قفل مفتاح Fn",
      subtitle: "تثبيت وضع مفاتيح الوظائف الأساسي",
      stateLabel: "للقراءة فقط",
    },
    controlType: "toggle",
    availableNow: false,
  },
  0x4531: {
    en: {
      title: "Keyboard OS Layout",
      subtitle: "Optimize modifier keys for Linux/Windows or macOS",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "تخطيط لوحة المفاتيح",
      subtitle: "مواءمة مفاتيح الاختصار مع نظام التشغيل",
      stateLabel: "للقراءة فقط",
    },
    controlType: "picker",
    availableNow: false,
  },
  0x1982: {
    en: {
      title: "Keyboard Backlighting",
      subtitle: "Adjust illumination brightness and sleep timeout",
      stateLabel: "Read-Only",
    },
    ar: {
      title: "إضاءة لوحة المفاتيح",
      subtitle: "ضبط سطوع الإضاءة الخلفية ومؤقت الإطفاء",
      stateLabel: "للقراءة فقط",
    },
    controlType: "slider",
    availableNow: false,
  },
};

export function deriveCapabilities(features: FeatureView[], lang: Lang): CapabilityRow[] {
  const rows: CapabilityRow[] = [];
  const seen = new Set<string>();

  for (const f of features) {
    if (f.hidden || f.obsolete || f.engineering) continue;
    const def = FEATURE_ROWS[f.id];
    if (!def) continue;
    const copy = def[lang];
    if (seen.has(copy.title)) continue;
    seen.add(copy.title);
    rows.push({
      key: `${f.id}-${f.index}`,
      title: copy.title,
      subtitle: copy.subtitle,
      stateLabel: copy.stateLabel,
      controlType: def.controlType,
      availableNow: def.availableNow,
    });
  }
  return rows;
}
