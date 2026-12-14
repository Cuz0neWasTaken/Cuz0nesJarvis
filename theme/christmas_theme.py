"""
Christmas Theme Palette, Presets, QSS Builders & Smooth Color Transitions.

Provides the complete festive dark-mode theming system for J.A.R.V.I.S.:
- 4 carefully calibrated high-contrast presets (`north_pole`, `evergreen_frost`,
  `winter_wonderland`, and the exact original `classic_jarvis`).
- Safe palette application onto the `C` color class with full 21-key coverage.
- Reusable festive QSS generators for panels, buttons, and scrollbars that remain
  compatible with live stylesheet retheming.
- Smooth `lerp_hex` and `PaletteLerp` helpers for animated theme transitions.
"""

from __future__ import annotations

import math
from typing import Any, Callable

# ── Defaults & Canonical Ordering ────────────────────────────────────────────

CHRISTMAS_ENABLED_DEFAULT: bool = True
DEFAULT_CHRISTMAS_PRESET: str = "north_pole"
CLASSIC_PRESET: str = "classic_jarvis"

PALETTE_KEYS: tuple[str, ...] = (
    "BG",
    "PANEL",
    "PANEL2",
    "BORDER",
    "BORDER_B",
    "BORDER_A",
    "PRI",
    "PRI_DIM",
    "PRI_GHO",
    "ACC",
    "ACC2",
    "GREEN",
    "GREEN_D",
    "RED",
    "MUTED_C",
    "TEXT",
    "TEXT_DIM",
    "TEXT_MED",
    "WHITE",
    "DARK",
    "BAR_BG",
)

# ── Theme Presets ────────────────────────────────────────────────────────────

THEME_PRESETS: dict[str, dict[str, Any]] = {
    "north_pole": {
        "name": "North Pole Crimson & Gold",
        "badge": "FESTIVE DEFAULT",
        "is_christmas": True,
        "preview_hex": "#ff4d5e",
        "accent_hex": "#ffd166",
        "description": "Deep evergreen midnight with holly crimson, warm starlight gold, and frosted pine accents.",
        "palette": {
            "BG":       "#050c0a",
            "PANEL":    "#081410",
            "PANEL2":   "#0c1d18",
            "BORDER":   "#1a4538",
            "BORDER_B": "#2b6e59",
            "BORDER_A": "#225747",
            "PRI":      "#ff4d5e",
            "PRI_DIM":  "#a82838",
            "PRI_GHO":  "#2a0b12",
            "ACC":      "#ffd166",
            "ACC2":     "#ffe699",
            "GREEN":    "#2ee68a",
            "GREEN_D":  "#199e5b",
            "RED":      "#ff3855",
            "MUTED_C":  "#ff5c7c",
            "TEXT":     "#edf9ff",
            "TEXT_DIM": "#6fa39a",
            "TEXT_MED": "#9fd4c8",
            "WHITE":    "#ffffff",
            "DARK":     "#040a08",
            "BAR_BG":   "#0d221c",
        },
    },
    "evergreen_frost": {
        "name": "Evergreen Pine & Frost",
        "badge": "PINE & FROST",
        "is_christmas": True,
        "preview_hex": "#5ce1e6",
        "accent_hex": "#22c55e",
        "description": "Spruce midnight paired with glacial frost-cyan, pine emerald, and warm candle gold.",
        "palette": {
            "BG":       "#040b0e",
            "PANEL":    "#071418",
            "PANEL2":   "#0b1d23",
            "BORDER":   "#14424d",
            "BORDER_B": "#247385",
            "BORDER_A": "#1b5968",
            "PRI":      "#5ce1e6",
            "PRI_DIM":  "#1f7a82",
            "PRI_GHO":  "#09272d",
            "ACC":      "#ffd166",
            "ACC2":     "#ffe8a3",
            "GREEN":    "#22c55e",
            "GREEN_D":  "#15803d",
            "RED":      "#f43f5e",
            "MUTED_C":  "#fb7185",
            "TEXT":     "#e8fbff",
            "TEXT_DIM": "#5c9aa6",
            "TEXT_MED": "#8fd3df",
            "WHITE":    "#f5fdff",
            "DARK":     "#03080b",
            "BAR_BG":   "#0c2229",
        },
    },
    "winter_wonderland": {
        "name": "Winter Wonderland",
        "badge": "WINTER ICE",
        "is_christmas": True,
        "preview_hex": "#7dd3fc",
        "accent_hex": "#fcd34d",
        "description": "Starry midnight navy illuminated by crystalline silver-blue, snowflake white, and champagne gold.",
        "palette": {
            "BG":       "#040914",
            "PANEL":    "#081124",
            "PANEL2":   "#0d1a33",
            "BORDER":   "#1b355c",
            "BORDER_B": "#3565a8",
            "BORDER_A": "#264c82",
            "PRI":      "#7dd3fc",
            "PRI_DIM":  "#2f71a8",
            "PRI_GHO":  "#0e2544",
            "ACC":      "#fcd34d",
            "ACC2":     "#fef08a",
            "GREEN":    "#34d399",
            "GREEN_D":  "#059669",
            "RED":      "#fb7185",
            "MUTED_C":  "#f472b6",
            "TEXT":     "#f0f9ff",
            "TEXT_DIM": "#6c8eb8",
            "TEXT_MED": "#a8c8e8",
            "WHITE":    "#ffffff",
            "DARK":     "#03060f",
            "BAR_BG":   "#10203d",
        },
    },
    "classic_jarvis": {
        "name": "Classic J.A.R.V.I.S",
        "badge": "CLASSIC",
        "is_christmas": False,
        "preview_hex": "#00d4ff",
        "accent_hex": "#ff6b00",
        "description": "Original high-contrast cyber-cyan HUD palette without festive overlays.",
        "palette": {
            "BG":       "#00060a",
            "PANEL":    "#010d14",
            "PANEL2":   "#010f18",
            "BORDER":   "#0d3347",
            "BORDER_B": "#1a5c7a",
            "BORDER_A": "#0f4060",
            "PRI":      "#00d4ff",
            "PRI_DIM":  "#007a99",
            "PRI_GHO":  "#001f2e",
            "ACC":      "#ff6b00",
            "ACC2":     "#ffcc00",
            "GREEN":    "#00ff88",
            "GREEN_D":  "#00aa55",
            "RED":      "#ff3355",
            "MUTED_C":  "#ff3366",
            "TEXT":     "#8ffcff",
            "TEXT_DIM": "#3a8a9a",
            "TEXT_MED": "#5ab8cc",
            "WHITE":    "#d8f8ff",
            "DARK":     "#000d14",
            "BAR_BG":   "#011520",
        },
    },
}


# ── Preset Resolution & Palette Application ──────────────────────────────────

def _normalize_preset_key(preset_name: Any) -> str:
    """Normalize a preset identifier string (case, whitespace, hyphens/spaces)."""
    if not isinstance(preset_name, str):
        return ""
    return preset_name.strip().lower().replace("-", "_").replace(" ", "_")


def resolve_preset_name(preset_name: str | None) -> str:
    """Normalize a preset name, falling back to `north_pole` if unknown."""
    key = _normalize_preset_key(preset_name)
    return key if key in THEME_PRESETS else DEFAULT_CHRISTMAS_PRESET


def get_preset_palette(preset_name: str = DEFAULT_CHRISTMAS_PRESET) -> dict[str, str]:
    """Return a copy of the 21-key color dictionary for the requested preset."""
    key = resolve_preset_name(preset_name)
    return dict(THEME_PRESETS[key]["palette"])


def _normalize_hex_token(value: Any, fallback: str) -> str:
    """Return canonical lowercase `#rrggbb` for valid hex inputs, else `fallback`."""
    if not isinstance(value, str):
        return fallback
    raw = value.strip()
    if not raw:
        return fallback
    try:
        r, g, b = hex_to_rgb(raw)
    except ValueError:
        return fallback
    return f"#{r:02x}{g:02x}{b:02x}"


def snapshot_palette(C_cls: Any) -> dict[str, str]:
    """Capture all 21 palette keys currently assigned on `C_cls`."""
    fallback = THEME_PRESETS[CLASSIC_PRESET]["palette"]
    return {
        k: _normalize_hex_token(getattr(C_cls, k, None), fallback[k])
        for k in PALETTE_KEYS
    }


def apply_christmas_palette(
    C_cls: Any,
    preset_name: str = DEFAULT_CHRISTMAS_PRESET,
) -> dict[str, str]:
    """
    Apply all 21 palette colors of `preset_name` directly onto `C_cls`.

    Returns a fresh dict copy of the applied palette (lowercase `#rrggbb` values).
    Unknown preset names safely fall back to `"north_pole"`.
    """
    palette = get_preset_palette(preset_name)
    for key, hex_val in palette.items():
        setattr(C_cls, key, hex_val)
    return palette


def is_christmas_preset(preset_name: str) -> bool:
    """Return True if `preset_name` is a festive Christmas preset."""
    key = _normalize_preset_key(preset_name)
    preset = THEME_PRESETS.get(key)
    return bool(preset and preset.get("is_christmas", False))


def get_preset_meta() -> list[dict[str, Any]]:
    """
    Return ordered UI metadata for all available theme presets.

    Each item contains `id`, `key`, `name`, `badge`, `is_christmas`,
    `preview_hex`, `accent_hex`, `description`, and a 5-color `swatches` list.
    """
    meta: list[dict[str, Any]] = []
    for key, preset in THEME_PRESETS.items():
        pal = preset["palette"]
        meta.append(
            {
                "id": key,
                "key": key,
                "name": preset["name"],
                "badge": preset["badge"],
                "is_christmas": bool(preset["is_christmas"]),
                "preview_hex": preset["preview_hex"],
                "accent_hex": preset["accent_hex"],
                "description": preset.get("description", ""),
                "swatches": [
                    pal["BG"],
                    pal["PANEL2"],
                    pal["PRI"],
                    pal["ACC"],
                    pal["GREEN"],
                ],
            }
        )
    return meta


# ── Festive QSS Stylesheet Builders ──────────────────────────────────────────

def _c(C_cls: Any, key: str) -> str:
    """Read a canonical lowercase hex token from `C_cls` for live-retheme safety."""
    fallback = THEME_PRESETS[DEFAULT_CHRISTMAS_PRESET]["palette"][key]
    return _normalize_hex_token(getattr(C_cls, key, None), fallback)


def build_festive_panel_qss(
    C_cls: Any,
    *,
    selector: str = "QFrame",
    radius: int = 8,
) -> str:
    """
    Build a frosted dark-mode festive panel stylesheet using colors from `C_cls`.

    Uses subtle vertical depth gradients, a crisp frosted top-edge highlight,
    and transparent child labels so nested widgets remain uncluttered. All hex
    tokens are emitted in lowercase canonical form so live `retheme_all_widgets`
    replacement matches reliably.
    """
    parts = [part.strip() for part in (selector or "").split(",") if part.strip()]
    if not parts:
        parts = ["QFrame"]
    root_sel = ", ".join(parts)
    label_sel = ", ".join(f"{part} QLabel" for part in parts)

    panel = _c(C_cls, "PANEL")
    panel2 = _c(C_cls, "PANEL2")
    border = _c(C_cls, "BORDER")
    border_b = _c(C_cls, "BORDER_B")
    text = _c(C_cls, "TEXT")
    r = 0 if radius is None else max(0, int(radius))

    return f"""
        {root_sel} {{
            background: qlineargradient(
                x1: 0, y1: 0, x2: 0, y2: 1,
                stop: 0 {panel2},
                stop: 1 {panel}
            );
            color: {text};
            border: 1px solid {border};
            border-top: 1px solid {border_b};
            border-radius: {r}px;
        }}
        {label_sel} {{
            background: transparent;
            border: none;
        }}
        QFrame[frameShape="4"], QFrame[frameShape="5"] {{
            background: transparent;
            border: none;
            border-radius: 0px;
            color: {border};
        }}
    """.strip()


def build_festive_button_qss(C_cls: Any, primary: bool = False) -> str:
    """
    Build a crisp, WCAG-AA compliant festive QPushButton stylesheet from `C_cls`.

    - `primary=True`: High-emphasis primary action button with deep jewel resting
      gradient, luminous high-contrast inverted hover/checked states (`DARK` on
      `PRI` / `ACC`, >= 6.1:1 across all presets), and warm gold focus rim.
    - `primary=False`: Frosted dark secondary button with subtle top highlight,
      crisp hover/checked states, and warm gold focus accent.
    """
    pri = _c(C_cls, "PRI")
    pri_dim = _c(C_cls, "PRI_DIM")
    pri_gho = _c(C_cls, "PRI_GHO")
    acc = _c(C_cls, "ACC")
    acc2 = _c(C_cls, "ACC2")
    panel = _c(C_cls, "PANEL")
    panel2 = _c(C_cls, "PANEL2")
    border = _c(C_cls, "BORDER")
    border_a = _c(C_cls, "BORDER_A")
    border_b = _c(C_cls, "BORDER_B")
    text = _c(C_cls, "TEXT")
    text_dim = _c(C_cls, "TEXT_DIM")
    white = _c(C_cls, "WHITE")
    dark = _c(C_cls, "DARK")
    bar_bg = _c(C_cls, "BAR_BG")

    if primary:
        return f"""
            QPushButton {{
                background: qlineargradient(
                    x1: 0, y1: 0, x2: 0, y2: 1,
                    stop: 0 {pri_dim},
                    stop: 0.45 {pri_gho},
                    stop: 1 {dark}
                );
                color: {white};
                border: 1px solid {pri};
                border-radius: 5px;
                padding: 5px 12px;
                font-weight: bold;
            }}
            QPushButton:focus {{
                border: 1px solid {acc};
                outline: none;
            }}
            QPushButton:hover {{
                background: {pri};
                color: {dark};
                border: 1px solid {acc};
            }}
            QPushButton:checked {{
                background: {pri};
                color: {dark};
                border: 1px solid {acc};
            }}
            QPushButton:checked:hover {{
                background: {acc};
                color: {dark};
                border: 1px solid {acc2};
            }}
            QPushButton:pressed, QPushButton:checked:pressed {{
                background: {pri_gho};
                color: {acc2};
                border: 1px solid {pri};
                padding-top: 6px;
                padding-bottom: 4px;
            }}
            QPushButton:disabled, QPushButton:checked:disabled {{
                background: {panel};
                color: {text_dim};
                border: 1px solid {border};
            }}
        """.strip()

    return f"""
        QPushButton {{
            background: qlineargradient(
                x1: 0, y1: 0, x2: 0, y2: 1,
                stop: 0 {panel2},
                stop: 1 {panel}
            );
            color: {text};
            border: 1px solid {border};
            border-top: 1px solid {border_a};
            border-radius: 5px;
            padding: 5px 11px;
        }}
        QPushButton:focus {{
            border: 1px solid {acc};
            outline: none;
        }}
        QPushButton:hover {{
            background: {pri_gho};
            color: {white};
            border: 1px solid {border_b};
        }}
        QPushButton:checked {{
            background: {pri_gho};
            color: {acc};
            border: 1px solid {pri};
        }}
        QPushButton:checked:hover {{
            background: {border};
            color: {acc2};
            border: 1px solid {acc};
        }}
        QPushButton:pressed, QPushButton:checked:pressed {{
            background: {dark};
            color: {pri};
            border: 1px solid {pri_dim};
            padding-top: 6px;
            padding-bottom: 4px;
        }}
        QPushButton:disabled, QPushButton:checked:disabled {{
            background: {dark};
            color: {text_dim};
            border: 1px solid {bar_bg};
        }}
    """.strip()


def build_festive_scrollbar_qss(C_cls: Any) -> str:
    """
    Build slim, frosted dark-mode vertical & horizontal QScrollBar styles
    matching `C_cls`, including a transparent dual-scrollbar corner rule.
    """
    bar_bg = _c(C_cls, "BAR_BG")
    border = _c(C_cls, "BORDER")
    border_b = _c(C_cls, "BORDER_B")
    pri_dim = _c(C_cls, "PRI_DIM")
    pri = _c(C_cls, "PRI")

    return f"""
        QScrollBar:vertical {{
            background: {bar_bg};
            width: 7px;
            margin: 2px 1px 2px 1px;
            border-radius: 3px;
            border: none;
        }}
        QScrollBar::handle:vertical {{
            background: {border_b};
            min-height: 28px;
            border-radius: 3px;
        }}
        QScrollBar::handle:vertical:hover {{
            background: {pri_dim};
        }}
        QScrollBar::handle:vertical:pressed {{
            background: {pri};
        }}
        QScrollBar::handle:vertical:disabled {{
            background: {border};
        }}
        QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {{
            height: 0px;
            width: 0px;
            border: none;
            background: transparent;
        }}
        QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical {{
            background: transparent;
        }}
        QScrollBar:horizontal {{
            background: {bar_bg};
            height: 7px;
            margin: 1px 2px 1px 2px;
            border-radius: 3px;
            border: none;
        }}
        QScrollBar::handle:horizontal {{
            background: {border_b};
            min-width: 28px;
            border-radius: 3px;
        }}
        QScrollBar::handle:horizontal:hover {{
            background: {pri_dim};
        }}
        QScrollBar::handle:horizontal:pressed {{
            background: {pri};
        }}
        QScrollBar::handle:horizontal:disabled {{
            background: {border};
        }}
        QScrollBar::add-line:horizontal, QScrollBar::sub-line:horizontal {{
            height: 0px;
            width: 0px;
            border: none;
            background: transparent;
        }}
        QScrollBar::add-page:horizontal, QScrollBar::sub-page:horizontal {{
            background: transparent;
        }}
        QAbstractScrollArea::corner {{
            background: transparent;
            border: none;
        }}
    """.strip()


# ── Color Math & Smooth Palette Interpolation ────────────────────────────────

_HEX_DIGITS = frozenset("0123456789abcdefABCDEF")


def hex_to_rgb(hex_color: str) -> tuple[int, int, int]:
    """Parse `#rrggbb` (or `#rgb`) hex string into an `(r, g, b)` tuple."""
    if not isinstance(hex_color, str):
        raise ValueError(f"Invalid hex color: {hex_color!r}")
    h = hex_color.strip().lstrip("#")
    if len(h) == 3:
        h = "".join(ch * 2 for ch in h)
    if len(h) != 6 or not all(ch in _HEX_DIGITS for ch in h):
        raise ValueError(f"Invalid hex color: {hex_color!r}")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def rgb_to_hex(r: int, g: int, b: int) -> str:
    """Format `(r, g, b)` integers clamped to 0..255 as lowercase `#rrggbb`."""
    rc = max(0, min(255, int(r)))
    gc = max(0, min(255, int(g)))
    bc = max(0, min(255, int(b)))
    return f"#{rc:02x}{gc:02x}{bc:02x}"


def _clamp_unit(value: float) -> float:
    """Clamp a numeric factor to [0.0, 1.0], safely handling NaN/Inf."""
    fv = float(value)
    if math.isnan(fv):
        return 0.0
    if fv <= 0.0:
        return 0.0
    if fv >= 1.0:
        return 1.0
    return fv


def _relative_luminance(hex_color: str) -> float:
    """Compute WCAG 2.1 relative luminance in [0.0, 1.0] for a hex color."""
    r, g, b = hex_to_rgb(hex_color)
    channels = []
    for ch in (r, g, b):
        srgb = ch / 255.0
        channels.append(
            srgb / 12.92 if srgb <= 0.03928 else ((srgb + 0.055) / 1.055) ** 2.4
        )
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]


def contrast_ratio(c1: str, c2: str) -> float:
    """Return the WCAG 2.1 contrast ratio (>= 1.0) between two hex colors."""
    l1 = _relative_luminance(c1)
    l2 = _relative_luminance(c2)
    hi, lo = (l1, l2) if l1 >= l2 else (l2, l1)
    return (hi + 0.05) / (lo + 0.05)


def lerp_hex(c1: str, c2: str, t: float) -> str:
    """Linearly interpolate between two hex colors `c1` and `c2` for `t` in [0, 1]."""
    tc = _clamp_unit(t)
    if tc == 0.0:
        r1, g1, b1 = hex_to_rgb(c1)
        return rgb_to_hex(r1, g1, b1)
    if tc == 1.0:
        r2, g2, b2 = hex_to_rgb(c2)
        return rgb_to_hex(r2, g2, b2)

    r1, g1, b1 = hex_to_rgb(c1)
    r2, g2, b2 = hex_to_rgb(c2)
    return rgb_to_hex(
        round(r1 + (r2 - r1) * tc),
        round(g1 + (g2 - g1) * tc),
        round(b1 + (b2 - b1) * tc),
    )


def _ease_out_cubic(t: float) -> float:
    tc = _clamp_unit(t)
    inv = 1.0 - tc
    return 1.0 - inv * inv * inv


def _coerce_palette(source: dict[str, str] | str | Any) -> dict[str, str]:
    """Accept a preset name string, a palette dictionary, or a `C`-like class."""
    if isinstance(source, str):
        return get_preset_palette(source)
    if isinstance(source, dict):
        out: dict[str, str] = {}
        for k, v in source.items():
            if v is None:
                continue
            val = v.strip().lower() if isinstance(v, str) else str(v).strip().lower()
            if val:
                out[str(k)] = val
        return out
    return snapshot_palette(source)


class PaletteLerp:
    """
    Smooth animated color transition helper between two theme palettes.

    Supports both:
    - Fixed-progress sampling via `sample(t)` (e.g., driven by a QVariantAnimation)
    - Delta-time stepping via `step(dt)` / `step_and_apply(dt, C_cls)`
    - Seamless mid-flight retargeting via `retarget(new_target)` without snapping.

    Endpoint RGB tuples are pre-parsed on initialization/reset for allocation-light
    60fps animation.
    """

    def __init__(
        self,
        start_palette: dict[str, str] | str | Any,
        end_palette: dict[str, str] | str | Any,
        duration_s: float = 0.35,
        easing: Callable[[float], float] | None = None,
    ) -> None:
        self._start: dict[str, str] = _coerce_palette(start_palette)
        self._end: dict[str, str] = _coerce_palette(end_palette)
        self._keys: tuple[str, ...] = ()
        self._pairs_rgb: tuple[tuple[str, tuple[int, int, int], tuple[int, int, int]], ...] = ()
        self._rebuild_cache()
        dur = float(duration_s)
        self._duration_s: float = max(1e-4, dur) if math.isfinite(dur) else 0.35
        self._easing: Callable[[float], float] = easing or _ease_out_cubic
        self._elapsed: float = 0.0
        self._progress: float = 0.0

    def _rebuild_cache(self) -> None:
        keys = tuple(dict.fromkeys((*self._start.keys(), *self._end.keys())))
        pairs: list[tuple[str, tuple[int, int, int], tuple[int, int, int]]] = []
        for key in keys:
            c1 = self._start.get(key) or self._end[key]
            c2 = self._end.get(key) or self._start[key]
            pairs.append((key, hex_to_rgb(c1), hex_to_rgb(c2)))
        self._keys = keys
        self._pairs_rgb = tuple(pairs)

    @property
    def progress(self) -> float:
        """Linear normalized progress in [0.0, 1.0]."""
        return self._progress

    @property
    def eased_progress(self) -> float:
        """Eased progress in [0.0, 1.0]."""
        return _clamp_unit(self._easing(self._progress))

    @property
    def elapsed(self) -> float:
        """Elapsed transition time in seconds."""
        return self._elapsed

    @property
    def duration_s(self) -> float:
        """Total transition duration in seconds."""
        return self._duration_s

    @property
    def finished(self) -> bool:
        """True once the transition has reached 1.0."""
        return self._progress >= 1.0

    def reset(
        self,
        start_palette: dict[str, str] | str | Any | None = None,
        end_palette: dict[str, str] | str | Any | None = None,
        duration_s: float | None = None,
    ) -> None:
        """Reset transition state, optionally updating endpoints and duration."""
        if start_palette is not None:
            self._start = _coerce_palette(start_palette)
        if end_palette is not None:
            self._end = _coerce_palette(end_palette)
        self._rebuild_cache()
        if duration_s is not None:
            dur = float(duration_s)
            self._duration_s = max(1e-4, dur) if math.isfinite(dur) else self._duration_s
        self._elapsed = 0.0
        self._progress = 0.0

    def retarget(
        self,
        new_end_palette: dict[str, str] | str | Any,
        duration_s: float | None = None,
    ) -> None:
        """Smoothly redirect an active transition from its current colors."""
        current = self.sample()
        self.reset(start_palette=current, end_palette=new_end_palette, duration_s=duration_s)

    def sample(self, t: float | None = None) -> dict[str, str]:
        """
        Compute the interpolated palette dict.

        If `t` is omitted, uses the internal eased progress.
        If `t` is provided, interpolates directly at `t` clamped to [0.0, 1.0].
        """
        factor = self.eased_progress if t is None else _clamp_unit(t)
        out: dict[str, str] = {}
        if factor == 0.0:
            for key, (r1, g1, b1), _ in self._pairs_rgb:
                out[key] = f"#{r1:02x}{g1:02x}{b1:02x}"
            return out
        if factor == 1.0:
            for key, _, (r2, g2, b2) in self._pairs_rgb:
                out[key] = f"#{r2:02x}{g2:02x}{b2:02x}"
            return out

        for key, (r1, g1, b1), (r2, g2, b2) in self._pairs_rgb:
            r = max(0, min(255, round(r1 + (r2 - r1) * factor)))
            g = max(0, min(255, round(g1 + (g2 - g1) * factor)))
            b = max(0, min(255, round(b1 + (b2 - b1) * factor)))
            out[key] = f"#{r:02x}{g:02x}{b:02x}"
        return out

    def step(self, dt: float) -> dict[str, str]:
        """Advance the transition by `dt` seconds and return the interpolated palette."""
        step_dt = float(dt)
        if not math.isfinite(step_dt) or step_dt < 0.0:
            step_dt = 0.0
        self._elapsed = min(self._duration_s, self._elapsed + step_dt)
        self._progress = min(1.0, self._elapsed / self._duration_s)
        return self.sample()

    def apply_to(self, C_cls: Any, t: float | None = None) -> dict[str, str]:
        """Sample the palette and write every color key onto `C_cls`."""
        pal = self.sample(t)
        for key, hex_val in pal.items():
            setattr(C_cls, key, hex_val)
        return pal

    def step_and_apply(self, dt: float, C_cls: Any) -> dict[str, str]:
        """Advance by `dt` seconds, write interpolated colors to `C_cls`, and return them."""
        pal = self.step(dt)
        for key, hex_val in pal.items():
            setattr(C_cls, key, hex_val)
        return pal


__all__ = [
    "CHRISTMAS_ENABLED_DEFAULT",
    "DEFAULT_CHRISTMAS_PRESET",
    "CLASSIC_PRESET",
    "PALETTE_KEYS",
    "THEME_PRESETS",
    "resolve_preset_name",
    "get_preset_palette",
    "snapshot_palette",
    "apply_christmas_palette",
    "is_christmas_preset",
    "get_preset_meta",
    "build_festive_panel_qss",
    "build_festive_button_qss",
    "build_festive_scrollbar_qss",
    "hex_to_rgb",
    "rgb_to_hex",
    "contrast_ratio",
    "lerp_hex",
    "PaletteLerp",
]
