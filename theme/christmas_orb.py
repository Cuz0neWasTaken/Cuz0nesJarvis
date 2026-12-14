"""Silky-smooth Christmas Snow-Globe Orb & upgraded Classic HUD renderer for JARVIS.

Provides delta-time spring/smoothed animation state (`ChristmasOrbState`),
physics updater (`step_christmas_orb`), and high-craft PyQt6 painter
(`paint_christmas_orb`) supporting both a festive Christmas Snow-Globe mode
and a butter-smooth upgraded Classic JARVIS HUD mode.
"""

from __future__ import annotations

import math
import random
import time
from dataclasses import dataclass, field
from typing import Any

from PyQt6.QtCore import QPointF, QRectF, Qt
from PyQt6.QtGui import (
    QBrush,
    QColor,
    QFont,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QRadialGradient,
)

# ---------------------------------------------------------------------------
# Optional sibling module imports with clean standalone fallbacks
# ---------------------------------------------------------------------------

try:
    from theme.smooth_animations import SmoothValue, SpringFloat  # type: ignore
except Exception:

    class SpringFloat:  # type: ignore[no-redef]
        """Critically/under-damped second-order spring for silky 60fps motion."""

        __slots__ = ("value", "target", "velocity", "stiffness", "damping")

        def __init__(
            self,
            value: float = 0.0,
            target: float = 0.0,
            stiffness: float = 180.0,
            damping: float = 20.0,
        ) -> None:
            self.value = float(value)
            self.target = float(target)
            self.velocity = 0.0
            self.stiffness = float(stiffness)
            self.damping = float(damping)

        def step(self, dt: float) -> float:
            dt = max(0.0, min(0.05, float(dt)))
            force = (self.target - self.value) * self.stiffness
            accel = force - self.velocity * self.damping
            self.velocity += accel * dt
            self.value += self.velocity * dt
            return self.value

    class SmoothValue:  # type: ignore[no-redef]
        """Frame-rate independent exponential damper."""

        __slots__ = ("value", "target", "speed")

        def __init__(
            self,
            value: float = 0.0,
            target: float = 0.0,
            speed: float = 10.0,
        ) -> None:
            self.value = float(value)
            self.target = float(target)
            self.speed = float(speed)

        def step(self, dt: float) -> float:
            dt = max(0.0, min(0.05, float(dt)))
            alpha = 1.0 - math.exp(-self.speed * dt)
            self.value += (self.target - self.value) * alpha
            return self.value


try:
    from theme.christmas_assets import (  # type: ignore
        draw_christmas_star,
        draw_fairy_bulb,
        draw_holly_cluster,
        draw_ornament_cap,
        draw_snowflake,
    )
except Exception:

    def draw_snowflake(
        painter: QPainter,
        x: float,
        y: float,
        radius: float,
        rotation_deg: float,
        alpha: int = 220,
        color: QColor | str | None = None,
        detail: int = 2,
    ) -> None:
        if radius <= 0.5 or alpha <= 0:
            return
        painter.save()
        try:
            painter.translate(x, y)
            painter.rotate(rotation_deg)
            col = QColor(color) if color is not None else QColor("#e8f8ff")
            col.setAlpha(max(0, min(255, int(alpha))))
            pen = QPen(col, max(0.9, radius * 0.12))
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            painter.setPen(pen)
            painter.setBrush(Qt.BrushStyle.NoBrush)
            for k in range(6):
                ang = math.radians(k * 60.0)
                ca, sa = math.cos(ang), math.sin(ang)
                painter.drawLine(QPointF(0.0, 0.0), QPointF(ca * radius, sa * radius))
                if detail >= 1 and radius >= 4.0:
                    b_r = radius * 0.58
                    b_len = radius * 0.34
                    bx, by = ca * b_r, sa * b_r
                    for sign in (-1.0, 1.0):
                        ba = ang + sign * math.radians(52.0)
                        painter.drawLine(
                            QPointF(bx, by),
                            QPointF(bx + math.cos(ba) * b_len, by + math.sin(ba) * b_len),
                        )
                if detail >= 2 and radius >= 7.0:
                    b2_r = radius * 0.30
                    b2_len = radius * 0.22
                    b2x, b2y = ca * b2_r, sa * b2_r
                    for sign in (-1.0, 1.0):
                        ba = ang + sign * math.radians(56.0)
                        painter.drawLine(
                            QPointF(b2x, b2y),
                            QPointF(b2x + math.cos(ba) * b2_len, b2y + math.sin(ba) * b2_len),
                        )
        finally:
            painter.restore()

    def draw_holly_cluster(
        painter: QPainter,
        x: float,
        y: float,
        scale: float = 1.0,
        rotation_deg: float = 0.0,
        alpha: int = 255,
    ) -> None:
        if scale <= 0.05 or alpha <= 0:
            return
        a = max(0, min(255, int(alpha)))
        painter.save()
        try:
            painter.translate(x, y)
            painter.rotate(rotation_deg)
            painter.scale(scale, scale)
            for sign in (-1.0, 1.0):
                painter.save()
                painter.rotate(sign * 34.0)
                path = QPainterPath()
                path.moveTo(0.0, 0.0)
                path.cubicTo(6.0, -7.0, 14.0, -6.0, 21.0, 0.0)
                path.cubicTo(14.0, 6.0, 6.0, 7.0, 0.0, 0.0)
                grad = QLinearGradient(0.0, -5.0, 20.0, 5.0)
                grad.setColorAt(0.0, QColor(20, 118, 66, a))
                grad.setColorAt(1.0, QColor(11, 68, 38, a))
                painter.setBrush(QBrush(grad))
                painter.setPen(QPen(QColor(95, 220, 145, int(a * 0.65)), 0.9))
                painter.drawPath(path)
                painter.setPen(QPen(QColor(150, 240, 185, int(a * 0.55)), 0.7))
                painter.drawLine(QPointF(2.0, 0.0), QPointF(17.5, 0.0))
                painter.restore()

            for bx, by in ((-2.8, 1.6), (2.8, 1.6), (0.0, -2.2)):
                berry = QRadialGradient(bx - 1.0, by - 1.0, 3.6)
                berry.setColorAt(0.0, QColor(255, 130, 145, a))
                berry.setColorAt(0.45, QColor(225, 28, 56, a))
                berry.setColorAt(1.0, QColor(125, 10, 26, a))
                painter.setBrush(QBrush(berry))
                painter.setPen(Qt.PenStyle.NoPen)
                painter.drawEllipse(QPointF(bx, by), 3.0, 3.0)
        finally:
            painter.restore()

    def draw_ornament_cap(
        painter: QPainter,
        cx: float,
        top_y: float,
        width: float,
        height: float,
        gold_color: str = "#ffd166",
        glow: float = 1.0,
    ) -> None:
        if width <= 1.0 or height <= 1.0:
            return
        painter.save()
        try:
            g = max(0.0, min(1.8, float(glow)))
            base = QColor(gold_color)
            dark = base.darker(175)
            hi = QColor("#fff6d6")

            # Hanging ring above cap
            ring_r = height * 0.42
            ring_cy = top_y - ring_r * 0.65
            painter.setPen(QPen(base, max(1.6, width * 0.075)))
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawEllipse(QPointF(cx, ring_cy), ring_r, ring_r)

            # Metallic trapezoid crown
            cap_rect = QRectF(cx - width * 0.5, top_y, width, height)
            grad = QLinearGradient(cap_rect.left(), top_y, cap_rect.right(), top_y)
            grad.setColorAt(0.0, dark)
            grad.setColorAt(0.28, base)
            grad.setColorAt(0.50, hi)
            grad.setColorAt(0.75, base)
            grad.setColorAt(1.0, dark)

            path = QPainterPath()
            r_top = width * 0.42
            r_bot = width * 0.52
            path.moveTo(cx - r_top, top_y)
            path.lineTo(cx + r_top, top_y)
            path.lineTo(cx + r_bot, top_y + height)
            path.quadTo(cx, top_y + height * 1.24, cx - r_bot, top_y + height)
            path.closeSubpath()

            painter.setBrush(QBrush(grad))
            painter.setPen(QPen(QColor(255, 244, 200, min(255, int(180 * g))), 1.0))
            painter.drawPath(path)

            # Subtle vertical fluting ridges
            painter.setPen(QPen(QColor(120, 82, 12, 120), 0.9))
            for frac in (-0.28, 0.0, 0.28):
                lx = cx + width * frac
                painter.drawLine(QPointF(lx, top_y + 1.5), QPointF(lx * 1.0, top_y + height * 0.92))
        finally:
            painter.restore()

    def draw_christmas_star(
        painter: QPainter,
        cx: float,
        cy: float,
        outer_r: float,
        inner_r: float,
        rotation_deg: float = 0.0,
        color: str = "#ffd166",
        glow: float = 1.0,
    ) -> None:
        if outer_r <= 0.5:
            return
        painter.save()
        try:
            g = max(0.0, min(2.0, float(glow)))
            base = QColor(color)
            if g > 0.05:
                halo_r = outer_r * (2.2 + 0.35 * g)
                halo = QRadialGradient(cx, cy, halo_r)
                c0 = QColor(base)
                c0.setAlpha(min(255, int(135 * g)))
                c1 = QColor(base)
                c1.setAlpha(min(255, int(42 * g)))
                c2 = QColor(base)
                c2.setAlpha(0)
                halo.setColorAt(0.0, c0)
                halo.setColorAt(0.45, c1)
                halo.setColorAt(1.0, c2)
                painter.setPen(Qt.PenStyle.NoPen)
                painter.setBrush(QBrush(halo))
                painter.drawEllipse(QPointF(cx, cy), halo_r, halo_r)

            painter.translate(cx, cy)
            painter.rotate(rotation_deg)

            pts: list[QPointF] = []
            for i in range(10):
                ang = math.radians(-90.0 + i * 36.0)
                rr = outer_r if i % 2 == 0 else inner_r
                pts.append(QPointF(math.cos(ang) * rr, math.sin(ang) * rr))

            path = QPainterPath()
            path.moveTo(pts[0])
            for pt in pts[1:]:
                path.lineTo(pt)
            path.closeSubpath()

            fill = QRadialGradient(0.0, 0.0, outer_r)
            fill.setColorAt(0.0, QColor("#fffbe6"))
            fill.setColorAt(0.55, base)
            fill.setColorAt(1.0, base.darker(135))
            painter.setBrush(QBrush(fill))
            painter.setPen(QPen(QColor(255, 250, 220, 210), 0.9))
            painter.drawPath(path)
        finally:
            painter.restore()

    def draw_fairy_bulb(
        painter: QPainter,
        x: float,
        y: float,
        radius: float,
        color_hex: str,
        intensity: float = 1.0,
    ) -> None:
        if radius <= 0.3:
            return
        painter.save()
        try:
            inten = max(0.15, min(1.6, float(intensity)))
            col = QColor(color_hex)

            # Soft outer glow
            glow_r = radius * (2.6 + 0.9 * inten)
            halo = QRadialGradient(x, y, glow_r)
            c0 = QColor(col)
            c0.setAlpha(min(255, int(155 * inten)))
            c1 = QColor(col)
            c1.setAlpha(min(255, int(48 * inten)))
            c2 = QColor(col)
            c2.setAlpha(0)
            halo.setColorAt(0.0, c0)
            halo.setColorAt(0.45, c1)
            halo.setColorAt(1.0, c2)
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(halo))
            painter.drawEllipse(QPointF(x, y), glow_r, glow_r)

            # Glass bulb core
            core = QRadialGradient(x - radius * 0.25, y - radius * 0.25, radius * 1.25)
            core.setColorAt(0.0, QColor(255, 255, 245, min(255, int(230 * inten))))
            core.setColorAt(0.45, col)
            core.setColorAt(1.0, col.darker(145))
            painter.setBrush(QBrush(core))
            painter.drawEllipse(QPointF(x, y), radius, radius)
        finally:
            painter.restore()


try:
    from theme.snow_engine import SnowSimulation as _ExternalSnowSimulation  # type: ignore
except Exception:
    _ExternalSnowSimulation = None


# ---------------------------------------------------------------------------
# Lightweight fallback SnowSimulation (used if theme.snow_engine unavailable)
# ---------------------------------------------------------------------------

class _FallbackSnowSimulation:
    """Lightweight 3-layer parallax crystal snow + subtle bottom drift."""

    def __init__(self, count: int = 58, seed: int = 1225) -> None:
        rng = random.Random(seed)
        self._rng = rng
        self._flakes: list[list[float]] = []
        # [u, v, layer(0..2), radius, rot_deg, rot_spd, phase, alpha]
        for _ in range(count):
            layer = rng.choices([0, 1, 2], weights=[0.48, 0.34, 0.18])[0]
            r = (
                rng.uniform(1.1, 2.2)
                if layer == 0
                else rng.uniform(2.3, 4.0)
                if layer == 1
                else rng.uniform(4.6, 7.2)
            )
            self._flakes.append([
                rng.random(),
                rng.random(),
                float(layer),
                r,
                rng.uniform(0.0, 360.0),
                rng.uniform(-34.0, 34.0),
                rng.uniform(0.0, math.tau),
                rng.uniform(0.42, 0.92) * (0.65 + 0.18 * layer),
            ])
        self._t = 0.0
        self._vortex_strength = 0.0
        self._vortex_cx = 0.5
        self._vortex_cy = 0.5

    def trigger_vortex(self, cx: float, cy: float, strength: float = 1.0) -> None:
        self._vortex_strength = max(self._vortex_strength, float(strength))
        self._vortex_cx = cx
        self._vortex_cy = cy

    def step(self, dt: float, width: float, height: float, speaking: bool = False) -> None:
        dt = max(0.0, min(0.05, float(dt)))
        self._t += dt
        self._vortex_strength = max(0.0, self._vortex_strength - dt * 1.4)
        wind = math.sin(self._t * 0.42) * 0.018 + math.sin(self._t * 1.15) * 0.008
        boost = 1.45 if speaking else 1.0
        h_norm = max(180.0, float(height))
        w_norm = max(180.0, float(width))

        for fl in self._flakes:
            layer = fl[2]
            speed_y = (18.0 + layer * 16.0) * boost / h_norm
            sway_x = (
                wind * (0.65 + 0.45 * layer)
                + math.sin(self._t * (0.9 + layer * 0.35) + fl[6]) * (8.0 + layer * 5.0) / w_norm
            )
            fl[0] = (fl[0] + sway_x * dt) % 1.0
            fl[1] += speed_y * dt
            fl[4] = (fl[4] + fl[5] * dt * (1.3 if speaking else 1.0)) % 360.0
            if fl[1] > 1.04:
                fl[1] = -0.04
                fl[0] = self._rng.random()

    def render(
        self,
        painter: QPainter,
        width: float,
        height: float,
        include_drift: bool = True,
        opacity: float = 1.0,
    ) -> None:
        if width <= 4 or height <= 4 or opacity <= 0.01:
            return
        painter.save()
        try:
            for fl in self._flakes:
                x = fl[0] * width
                y = fl[1] * height
                layer = int(fl[2])
                r = fl[3]
                alpha = int(max(0, min(255, fl[7] * 255.0 * opacity)))
                if layer == 2:
                    draw_snowflake(
                        painter,
                        x,
                        y,
                        r,
                        fl[4],
                        alpha=alpha,
                        color="#e6f7ff",
                        detail=1,
                    )
                else:
                    glow = QRadialGradient(x, y, r * 1.8)
                    glow.setColorAt(0.0, QColor(242, 251, 255, alpha))
                    glow.setColorAt(0.55, QColor(200, 236, 255, int(alpha * 0.48)))
                    glow.setColorAt(1.0, QColor(200, 236, 255, 0))
                    painter.setPen(Qt.PenStyle.NoPen)
                    painter.setBrush(QBrush(glow))
                    painter.drawEllipse(QPointF(x, y), r * 1.8, r * 1.8)

            if include_drift:
                drift_h = max(12.0, min(24.0, height * 0.042))
                path = QPainterPath()
                path.moveTo(0.0, height)
                path.lineTo(0.0, height - drift_h * 0.58)
                steps = 8
                for i in range(1, steps + 1):
                    px = width * (i / steps)
                    wave = (
                        math.sin(i * 1.05 + 0.4) * drift_h * 0.28
                        + math.cos(i * 2.1) * drift_h * 0.12
                    )
                    py = height - drift_h * 0.55 - wave
                    path.lineTo(px, py)
                path.lineTo(width, height)
                path.closeSubpath()

                grad = QLinearGradient(0.0, height - drift_h * 1.1, 0.0, height)
                grad.setColorAt(0.0, QColor(225, 245, 255, int(68 * opacity)))
                grad.setColorAt(0.45, QColor(195, 228, 248, int(44 * opacity)))
                grad.setColorAt(1.0, QColor(150, 200, 232, int(26 * opacity)))
                painter.setPen(Qt.PenStyle.NoPen)
                painter.setBrush(QBrush(grad))
                painter.drawPath(path)
        finally:
            painter.restore()


# ---------------------------------------------------------------------------
# Constants & color helpers
# ---------------------------------------------------------------------------

WAVEFORM_BAR_COUNT = 36
FAIRY_BULB_COUNT = 12
FAIRY_BULB_COLORS: tuple[str, ...] = (
    "#ffd166",  # Warm Christmas gold
    "#ff4d6d",  # Festive crimson
    "#2ee89a",  # Aurora emerald
    "#72efdd",  # Glacial ice cyan
)


def _c_attr(C_cls: Any, name: str, default: str) -> str:
    if C_cls is None:
        return default
    val = getattr(C_cls, name, default)
    return val if isinstance(val, str) and val else default


def _qcol(hex_str: str, alpha: int = 255) -> QColor:
    c = QColor(hex_str)
    if not c.isValid():
        c = QColor("#00d4ff")
    c.setAlpha(max(0, min(255, int(alpha))))
    return c


def _lerp_qcol(c1: QColor, c2: QColor, t: float, alpha: int | None = None) -> QColor:
    t = max(0.0, min(1.0, float(t)))
    r = int(round(c1.red() + (c2.red() - c1.red()) * t))
    g = int(round(c1.green() + (c2.green() - c1.green()) * t))
    b = int(round(c1.blue() + (c2.blue() - c1.blue()) * t))
    if alpha is None:
        a = int(round(c1.alpha() + (c2.alpha() - c1.alpha()) * t))
    else:
        a = max(0, min(255, int(alpha)))
    return QColor(r, g, b, a)


def _center_crop_square_rect(px: QPixmap) -> QRectF:
    """Return the largest centered square source rect inside `px` to prevent aspect distortion."""
    pw = float(px.width())
    ph = float(px.height())
    side = min(pw, ph)
    return QRectF((pw - side) * 0.5, (ph - side) * 0.5, side, side)


def _fit_orb_font(
    p: QPainter,
    family: str,
    max_pt: int,
    min_pt: int,
    max_w: float,
    text: str,
    letter_spacing: float = 114.0,
) -> QFont:
    """Choose the largest bold font size in `[min_pt, max_pt]` that fits inside `max_w`."""
    pt = max(min_pt, max_pt)
    while pt >= min_pt:
        font = QFont(family, pt, QFont.Weight.Bold)
        font.setLetterSpacing(QFont.SpacingType.PercentageSpacing, letter_spacing)
        p.setFont(font)
        if not text or p.fontMetrics().horizontalAdvance(text) <= max_w:
            return font
        pt -= 1
    font = QFont(family, min_pt, QFont.Weight.Bold)
    font.setLetterSpacing(QFont.SpacingType.PercentageSpacing, max(100.0, letter_spacing - 8.0))
    p.setFont(font)
    return font


def _christmas_orb_palette(C_cls: Any) -> dict[str, QColor | str]:
    """Derive a festive snow-globe color scheme harmonized with the active Christmas preset.

    - North Pole (warm crimson `PRI`, default): iconic ruby/crimson & starlight gold.
    - Evergreen Frost (teal-cyan `PRI`): deep spruce-emerald & glacial frost-teal with warm gold.
    - Winter Wonderland (ice-blue `PRI`): deep sapphire midnight & crystalline ice-silver with champagne gold.
    """
    pri = _qcol(_c_attr(C_cls, "PRI", "#ff4d5e"))
    acc = _qcol(_c_attr(C_cls, "ACC", "#ffd166"))
    acc_hex = acc.name() if acc.isValid() else "#ffd166"
    r, g, b = pri.red(), pri.green(), pri.blue()

    if b > g + 14 and b > r + 32:
        # Winter Wonderland (icy sapphire & silver-blue)
        return {
            "globe_core": QColor("#e6f6ff"),
            "globe_mid": QColor("#1f68a8"),
            "globe_deep": QColor("#0c2448"),
            "globe_edge": QColor("#050d1e"),
            "halo_core": acc,
            "halo_mid": QColor("#38bdf8"),
            "halo_rim": QColor("#818cf8"),
            "bezel_hi": QColor("#fff7db"),
            "bezel_mid": acc,
            "bezel_lo": QColor("#9e7a28"),
            "gold_hex": acc_hex,
            "aurora_1": QColor(125, 211, 252),
            "aurora_2": QColor(147, 197, 253),
            "aurora_3": QColor(196, 165, 255),
            "scanner_a": QColor("#7dd3fc"),
            "scanner_b": QColor("#f5fbff"),
        }
    if g > r + 20 and b > r + 20:
        # Evergreen Frost (spruce emerald & glacial cyan)
        return {
            "globe_core": QColor("#d9fff4"),
            "globe_mid": QColor("#127a66"),
            "globe_deep": QColor("#07332b"),
            "globe_edge": QColor("#031412"),
            "halo_core": acc,
            "halo_mid": QColor("#22c55e"),
            "halo_rim": QColor("#38bdf8"),
            "bezel_hi": QColor("#fff5cc"),
            "bezel_mid": acc,
            "bezel_lo": QColor("#a87b1e"),
            "gold_hex": acc_hex,
            "aurora_1": QColor(34, 224, 146),
            "aurora_2": QColor(92, 225, 230),
            "aurora_3": QColor(160, 232, 180),
            "scanner_a": QColor("#22c55e"),
            "scanner_b": QColor("#f2fbff"),
        }
    # North Pole default (iconic ruby/crimson & warm Christmas gold)
    return {
        "globe_core": QColor("#ffdf85"),
        "globe_mid": QColor("#c81d38"),
        "globe_deep": QColor("#52081a"),
        "globe_edge": QColor("#1e040c"),
        "halo_core": QColor("#ffd166"),
        "halo_mid": QColor("#e63946"),
        "halo_rim": QColor("#38bdf8"),
        "bezel_hi": QColor("#fff3c4"),
        "bezel_mid": QColor("#ffd166"),
        "bezel_lo": QColor("#b8861e"),
        "gold_hex": "#ffd166",
        "aurora_1": QColor(42, 232, 152),
        "aurora_2": QColor(64, 212, 255),
        "aurora_3": QColor(186, 128, 255),
        "scanner_a": QColor("#e63946"),
        "scanner_b": QColor("#f5fbff"),
    }


def _make_snow_sim() -> Any:
    if _ExternalSnowSimulation is not None:
        try:
            return _ExternalSnowSimulation()
        except Exception:
            pass
    return _FallbackSnowSimulation()


def _init_stars(count: int = 46, seed: int = 2025) -> list[tuple[float, float, float, float, float]]:
    rng = random.Random(seed)
    stars: list[tuple[float, float, float, float, float]] = []
    for _ in range(count):
        stars.append((
            rng.uniform(0.02, 0.98),       # u
            rng.uniform(0.02, 0.68),       # v (mostly upper sky)
            rng.uniform(0.7, 2.0),         # radius
            rng.uniform(0.0, math.tau),    # phase
            rng.uniform(1.2, 3.6),         # twinkle speed
        ))
    return stars


def _init_globe_flakes(count: int = 38, seed: int = 777) -> list[dict[str, float]]:
    rng = random.Random(seed)
    flakes: list[dict[str, float]] = []
    for _ in range(count):
        ang = rng.uniform(0.0, math.tau)
        rad = math.sqrt(rng.uniform(0.04, 0.86))
        flakes.append({
            "nx": math.cos(ang) * rad,
            "ny": math.sin(ang) * rad,
            "z": rng.uniform(0.45, 1.0),
            "size": rng.uniform(1.0, 2.7),
            "phase": rng.uniform(0.0, math.tau),
            "fall": rng.uniform(0.10, 0.26),
            "swirl": rng.uniform(0.45, 1.35) * rng.choice((-1.0, 1.0)),
            "gold": 1.0 if rng.random() < 0.28 else 0.0,
        })
    return flakes


# ---------------------------------------------------------------------------
# State Dataclass
# ---------------------------------------------------------------------------

@dataclass
class ChristmasOrbState:
    """Delta-time smooth physics & visual state for the JARVIS Christmas Orb."""

    scale: SpringFloat = field(
        default_factory=lambda: SpringFloat(value=1.0, target=1.0, stiffness=145.0, damping=15.5)
    )
    halo: SpringFloat = field(
        default_factory=lambda: SpringFloat(value=60.0, target=60.0, stiffness=85.0, damping=14.0)
    )
    speech_energy: SmoothValue = field(
        default_factory=lambda: SmoothValue(value=0.0, target=0.0, speed=7.5)
    )
    muted_blend: SmoothValue = field(
        default_factory=lambda: SmoothValue(value=0.0, target=0.0, speed=6.5)
    )
    thinking_blend: SmoothValue = field(
        default_factory=lambda: SmoothValue(value=0.0, target=0.0, speed=6.0)
    )
    waveform_bars: list[SmoothValue] = field(
        default_factory=lambda: [
            SmoothValue(value=3.0, target=3.0, speed=12.5 + (i % 5) * 1.1)
            for i in range(WAVEFORM_BAR_COUNT)
        ]
    )

    ring_angles: list[float] = field(default_factory=lambda: [0.0, 120.0, 240.0])
    fairy_orbit_deg: float = 0.0
    scan_angle: float = 0.0
    scan_angle2: float = 180.0
    aurora_phase: float = 0.0
    twinkle_phase: float = 0.0
    star_pulse_phase: float = 0.0
    badge_pulse_phase: float = 0.0

    pulse_rings: list[dict[str, float]] = field(
        default_factory=lambda: [
            {"r": 0.30, "style": 0.0},
            {"r": 0.54, "style": 1.0},
        ]
    )
    globe_flakes: list[dict[str, float]] = field(default_factory=_init_globe_flakes)
    stardust: list[dict[str, float]] = field(default_factory=list)
    stars: list[tuple[float, float, float, float, float]] = field(
        default_factory=_init_stars
    )
    snow_sim: Any = field(default_factory=_make_snow_sim)

    elapsed: float = 0.0
    last_t: float = field(default_factory=time.perf_counter)
    _was_speaking: bool = False
    _pulse_cooldown: float = 0.45
    _stardust_accum: float = 0.0


# ---------------------------------------------------------------------------
# Physics / Simulation Step
# ---------------------------------------------------------------------------

def _spawn_stardust(
    state: ChristmasOrbState,
    count: int = 1,
    burst: bool = False,
) -> None:
    """Spawn golden stardust & frost particles in orb-normalized coordinates."""
    for _ in range(count):
        if len(state.stardust) >= 72:
            break
        ang = random.uniform(0.0, math.tau)
        start_r = random.uniform(0.25, 0.31)
        speed = random.uniform(0.14, 0.30) if burst else random.uniform(0.08, 0.20)
        state.stardust.append({
            "nx": math.cos(ang) * start_r,
            "ny": math.sin(ang) * start_r,
            "vx": math.cos(ang) * speed,
            "vy": math.sin(ang) * speed - random.uniform(0.02, 0.07),
            "life": 1.0,
            "decay": random.uniform(0.55, 0.95) if not burst else random.uniform(0.65, 1.05),
            "size": random.uniform(1.6, 3.6),
            "kind": 1.0 if random.random() < 0.65 else 0.0,  # 1=gold, 0=frost
            "twinkle": random.uniform(0.0, math.tau),
        })


def step_christmas_orb(
    state: ChristmasOrbState,
    dt: float,
    width: float,
    height: float,
    speaking: bool,
    muted: bool,
    hud_state: str,
) -> None:
    """Advance all Christmas Orb springs, snow-globe swirl, aurora, rings, and waveform.

    Clamps `dt` to `[0.0, 0.05]` so tab switches or hiccups never cause physics spikes.
    """
    try:
        dt_f = float(dt)
    except (TypeError, ValueError):
        dt_f = 0.0
    if not math.isfinite(dt_f):
        dt_f = 0.0
    dt = max(0.0, min(0.05, dt_f))
    try:
        w_in = float(width or 1.0)
    except (TypeError, ValueError):
        w_in = 1.0
    try:
        h_in = float(height or 1.0)
    except (TypeError, ValueError):
        h_in = 1.0
    w_safe = max(1.0, w_in) if math.isfinite(w_in) else 1.0
    h_safe = max(1.0, h_in) if math.isfinite(h_in) else 1.0
    state.last_t = time.perf_counter()
    state.elapsed += dt
    t = state.elapsed

    st_upper = (hud_state or "").upper()
    is_thinking = (not muted) and (not speaking) and (st_upper in ("THINKING", "PROCESSING"))
    eff_speaking = bool(speaking and not muted)

    # Smooth state envelopes
    state.speech_energy.target = 1.0 if eff_speaking else 0.0
    state.muted_blend.target = 1.0 if muted else 0.0
    state.thinking_blend.target = 1.0 if is_thinking else 0.0

    se = state.speech_energy.step(dt)
    mb = state.muted_blend.step(dt)
    tb = state.thinking_blend.step(dt)

    # Celebratory burst & snow vortex when speech begins
    if eff_speaking and not state._was_speaking:
        _spawn_stardust(state, count=14, burst=True)
        if hasattr(state.snow_sim, "trigger_vortex"):
            try:
                state.snow_sim.trigger_vortex(w_safe * 0.5, h_safe * 0.46, 1.25)
            except Exception:
                pass
    state._was_speaking = eff_speaking

    # Organic multi-harmonic voice cadence (smooth, zero random jitter)
    voice_cadence = (
        0.54
        + 0.24 * math.sin(t * 6.4)
        + 0.16 * math.sin(t * 10.9 + 1.2)
        + 0.10 * math.cos(t * 15.7 + 2.5)
    )
    voice_cadence = max(0.15, min(1.0, voice_cadence))

    # Spring targets for scale and halo
    idle_breath = 1.0 + 0.011 * math.sin(t * 2.05)
    think_pulse = 1.014 + 0.016 * math.sin(t * 4.1)
    speak_scale = 1.032 + 0.062 * voice_cadence
    muted_scale = 0.978

    base_scale = idle_breath * (1.0 - tb) + think_pulse * tb
    active_scale = base_scale * (1.0 - se) + speak_scale * se
    state.scale.target = active_scale * (1.0 - mb) + muted_scale * mb
    state.scale.step(dt)

    idle_halo = 64.0 + 10.0 * math.sin(t * 1.65)
    think_halo = 96.0 + 18.0 * math.sin(t * 3.4)
    speak_halo = 142.0 + 44.0 * voice_cadence
    muted_halo = 24.0

    base_halo = idle_halo * (1.0 - tb) + think_halo * tb
    active_halo = base_halo * (1.0 - se) + speak_halo * se
    state.halo.target = active_halo * (1.0 - mb) + muted_halo * mb
    state.halo.step(dt)

    # Smooth phases & ring rotations (deg/sec)
    rate_boost = 1.0 + 1.15 * se + 0.45 * tb - 0.55 * mb
    ring_speeds = (22.0, -15.5, 34.0)
    for i, spd in enumerate(ring_speeds):
        state.ring_angles[i] = (state.ring_angles[i] + spd * rate_boost * dt) % 360.0

    state.fairy_orbit_deg = (state.fairy_orbit_deg + (9.5 + 14.0 * se) * dt) % 360.0
    state.scan_angle = (state.scan_angle + (52.0 + 88.0 * se + 32.0 * tb) * dt) % 360.0
    state.scan_angle2 = (state.scan_angle2 - (32.0 + 54.0 * se + 18.0 * tb) * dt) % 360.0
    state.aurora_phase += dt * (0.48 + 0.35 * se)
    state.twinkle_phase += dt * (2.6 + 1.8 * se)
    state.star_pulse_phase += dt * (2.1 + 2.4 * se)
    state.badge_pulse_phase += dt * 3.2

    # Expanding frost/gold pulse rings (normalized to fw)
    pulse_spd = (0.14 + 0.22 * se + 0.06 * tb) * (1.0 - 0.55 * mb)
    next_pulses: list[dict[str, float]] = []
    for pr in state.pulse_rings:
        nr = pr["r"] + pulse_spd * dt
        if nr < 0.76:
            pr["r"] = nr
            next_pulses.append(pr)
    state.pulse_rings = next_pulses

    state._pulse_cooldown -= dt
    if state._pulse_cooldown <= 0.0 and len(state.pulse_rings) < 3 and not muted:
        style = 1.0 if (eff_speaking or (int(t) % 2 == 0)) else 0.0
        state.pulse_rings.append({"r": 0.26, "style": style})
        state._pulse_cooldown = 0.62 if eff_speaking else (1.15 if is_thinking else 1.75)

    # Swirling interior snow-globe flakes
    swirl_boost = 0.22 + 1.55 * se + 0.42 * tb
    for fl in state.globe_flakes:
        nx, ny = fl["nx"], fl["ny"]
        # Tangential vortex swirl inside the glass globe
        ang_step = fl["swirl"] * swirl_boost * dt
        ca, sa = math.cos(ang_step), math.sin(ang_step)
        rx = nx * ca - ny * sa
        ry = nx * sa + ny * ca

        # Gentle snow-globe fall + slight buoyancy swirl when speaking
        fall_dir = fl["fall"] * (1.0 - 0.72 * se)
        ry += fall_dir * dt
        rx += math.sin(t * 1.4 + fl["phase"]) * 0.065 * dt

        dist2 = rx * rx + ry * ry
        if dist2 > 0.86 * 0.86:
            # Wrap gently back near top or opposite chord inside the sphere
            if ry > 0.45 and se < 0.45:
                rx = random.uniform(-0.62, 0.62)
                ry = -math.sqrt(max(0.02, 0.78 * 0.78 - rx * rx)) * random.uniform(0.82, 0.98)
            else:
                inv = 0.84 / max(0.001, math.sqrt(dist2))
                rx *= inv
                ry *= inv
        fl["nx"] = rx
        fl["ny"] = ry

    # Golden stardust & frost particles radiating from orb
    spawn_rate = 18.0 * se + 3.2 * tb + 1.2 * (1.0 - mb)
    if not muted:
        state._stardust_accum += spawn_rate * dt
        while state._stardust_accum >= 1.0:
            state._stardust_accum -= 1.0
            _spawn_stardust(state, count=1, burst=False)

    drag = math.exp(-1.55 * dt)
    alive_dust: list[dict[str, float]] = []
    for p in state.stardust:
        p["nx"] += p["vx"] * dt
        p["ny"] += p["vy"] * dt
        p["vx"] *= drag
        p["vy"] = p["vy"] * drag - 0.025 * dt  # subtle upward warmth lift
        p["life"] -= p["decay"] * dt
        if p["life"] > 0.0:
            alive_dust.append(p)
    state.stardust = alive_dust

    # Background snow simulation
    if state.snow_sim is not None and hasattr(state.snow_sim, "step"):
        try:
            state.snow_sim.step(dt, max(1, int(w_safe)), max(1, int(h_safe)), speaking=eff_speaking)
        except Exception:
            pass

    # 36 smooth multi-harmonic waveform bars (NO harsh random jumping)
    n_bars = len(state.waveform_bars)
    if n_bars > 0:
        half = max(1.0, (n_bars - 1) * 0.5)
        for i, bar in enumerate(state.waveform_bars):
            x_norm = (i - half) / half  # -1 .. +1
            bell = math.exp(-(x_norm * x_norm) * 2.15)

            # Multi-harmonic standing/traveling voice spectrum
            h1 = 0.5 + 0.5 * math.sin(t * 7.6 + i * 0.44)
            h2 = 0.5 + 0.5 * math.sin(-t * 11.4 + i * 0.79 + 1.25)
            h3 = 0.5 + 0.5 * math.cos(t * 4.5 + i * 0.24 - 0.7)
            h4 = 0.5 + 0.5 * math.sin(t * 14.8 - i * 0.52 + 2.1)
            harmonic = 0.40 * h1 + 0.28 * h2 + 0.18 * h3 + 0.14 * h4

            speak_h = 3.2 + 18.8 * (0.24 + 0.76 * bell) * voice_cadence * (0.30 + 0.70 * harmonic)
            think_h = 2.8 + 8.6 * (0.35 + 0.65 * bell) * (0.5 + 0.5 * math.sin(t * 4.4 - i * 0.36))
            idle_h = 2.4 + 2.6 * (0.4 + 0.6 * bell) * (0.5 + 0.5 * math.sin(t * 2.3 + i * 0.34))
            muted_h = 2.0

            base_h = idle_h * (1.0 - tb) + think_h * tb
            active_h = base_h * (1.0 - se) + speak_h * se
            bar.target = active_h * (1.0 - mb) + muted_h * mb
            bar.step(dt)


# ---------------------------------------------------------------------------
# Painting Helpers — Christmas Mode
# ---------------------------------------------------------------------------

def _paint_winter_sky_and_aurora(
    p: QPainter,
    state: ChristmasOrbState,
    W: float,
    H: float,
    C_cls: Any,
) -> None:
    """Layer 1: Deep starry winter midnight sky + Aurora Borealis + twinkling stars."""
    bg_col = _qcol(_c_attr(C_cls, "BG", "#040b16"))
    zenith = _lerp_qcol(QColor("#020814"), bg_col, 0.35, 255)
    mid = _lerp_qcol(QColor("#07182c"), bg_col, 0.25, 255)
    horizon = _lerp_qcol(QColor("#0c243a"), bg_col, 0.22, 255)

    sky = QLinearGradient(0.0, 0.0, 0.0, H)
    sky.setColorAt(0.0, zenith)
    sky.setColorAt(0.58, mid)
    sky.setColorAt(1.0, horizon)
    p.fillRect(QRectF(0.0, 0.0, W, H), sky)

    # Shimmering Aurora Borealis ribbons across upper sky
    pal = _christmas_orb_palette(C_cls)
    a1: QColor = pal["aurora_1"]  # type: ignore[assignment]
    a2: QColor = pal["aurora_2"]  # type: ignore[assignment]
    a3: QColor = pal["aurora_3"]  # type: ignore[assignment]
    phase = state.aurora_phase
    energy = state.speech_energy.value
    ribbons = (
        (0.14, 0.16, 0.055, 1.0, QColor(a1.red(), a1.green(), a1.blue(), int(44 + 22 * energy)), QColor(a1.red(), a1.green(), a1.blue(), 0)),
        (0.22, 0.19, 0.048, -0.78, QColor(a2.red(), a2.green(), a2.blue(), int(38 + 18 * energy)), QColor(a2.red(), a2.green(), a2.blue(), 0)),
        (0.10, 0.14, 0.040, 1.35, QColor(a3.red(), a3.green(), a3.blue(), int(24 + 14 * energy)), QColor(255, 209, 102, 0)),
    )
    steps = 18
    for idx, (y_frac, band_h, amp, freq, c_top, c_bot) in enumerate(ribbons):
        top_pts: list[QPointF] = []
        bot_pts: list[QPointF] = []
        base_y = H * y_frac
        thick = H * band_h
        for s in range(steps + 1):
            u = s / steps
            x = W * u
            wave = (
                math.sin(u * math.tau * 1.15 + phase * freq + idx * 1.4) * (H * amp)
                + math.cos(u * math.tau * 2.1 - phase * 0.7 + idx) * (H * amp * 0.35)
            )
            y0 = base_y + wave
            local_t = thick * (0.72 + 0.38 * math.sin(u * math.pi + phase * 0.5 + idx))
            top_pts.append(QPointF(x, y0))
            bot_pts.append(QPointF(x, y0 + local_t))

        path = QPainterPath()
        path.moveTo(top_pts[0])
        for pt in top_pts[1:]:
            path.lineTo(pt)
        for pt in reversed(bot_pts):
            path.lineTo(pt)
        path.closeSubpath()

        grad = QLinearGradient(0.0, base_y - H * amp, 0.0, base_y + thick + H * amp)
        grad.setColorAt(0.0, QColor(c_top.red(), c_top.green(), c_top.blue(), 0))
        grad.setColorAt(0.28, c_top)
        grad.setColorAt(0.68, QColor(c_top.red(), c_top.green(), c_top.blue(), c_top.alpha() // 2))
        grad.setColorAt(1.0, c_bot)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(grad))
        p.drawPath(path)

    # Twinkling winter stars
    t = state.elapsed
    for u, v, r, st_phase, spd in state.stars:
        sx = u * W
        sy = v * H
        tw = 0.35 + 0.65 * (0.5 + 0.5 * math.sin(t * spd + st_phase))
        a = int(65 + 175 * tw)
        col = QColor(235, 246, 255, a) if (int(st_phase * 10) % 4 != 0) else QColor(255, 232, 175, a)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(col))
        p.drawEllipse(QPointF(sx, sy), r * (0.8 + 0.35 * tw), r * (0.8 + 0.35 * tw))
        if r > 1.45 and tw > 0.72:
            glint = r * 2.4 * tw
            p.setPen(QPen(QColor(col.red(), col.green(), col.blue(), int(a * 0.55)), 0.7))
            p.drawLine(QPointF(sx - glint, sy), QPointF(sx + glint, sy))
            p.drawLine(QPointF(sx, sy - glint), QPointF(sx, sy + glint))


def _paint_festive_halo_and_pulses(
    p: QPainter,
    state: ChristmasOrbState,
    cx: float,
    cy: float,
    fw: float,
    C_cls: Any = None,
) -> None:
    """Layer 3: Luminous radial festive halo, expanding frost pulse rings, compass ticks."""
    halo_val = max(12.0, min(220.0, state.halo.value))
    mb = state.muted_blend.value
    se = state.speech_energy.value
    pal = _christmas_orb_palette(C_cls)

    # Multi-stop radial aura behind orb
    outer_r = fw * (0.48 + 0.05 * se)
    grad = QRadialGradient(cx, cy, outer_r)
    core_col = _lerp_qcol(pal["halo_core"], QColor("#b84a62"), mb)  # type: ignore[arg-type]
    mid_col = _lerp_qcol(pal["halo_mid"], QColor("#6e364c"), mb)    # type: ignore[arg-type]
    rim_col = _lerp_qcol(pal["halo_rim"], QColor("#4a5568"), mb)    # type: ignore[arg-type]

    core_col.setAlpha(min(255, int(halo_val * 0.58)))
    mid_col.setAlpha(min(255, int(halo_val * 0.30)))
    rim_col.setAlpha(min(255, int(halo_val * 0.16)))
    fade_col = QColor(rim_col.red(), rim_col.green(), rim_col.blue(), 0)

    grad.setColorAt(0.0, core_col)
    grad.setColorAt(0.42, mid_col)
    grad.setColorAt(0.72, rim_col)
    grad.setColorAt(1.0, fade_col)
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(QBrush(grad))
    p.drawEllipse(QPointF(cx, cy), outer_r, outer_r)

    # Expanding frost & gold pulse rings
    for pr in state.pulse_rings:
        r_px = fw * pr["r"]
        frac = max(0.0, min(1.0, 1.0 - (pr["r"] - 0.26) / 0.50))
        a = int(165 * frac * (1.0 - 0.6 * mb))
        if a <= 2:
            continue
        base = QColor("#ffd166") if pr.get("style", 0.0) > 0.5 else QColor("#9be8ff")
        # Soft outer bloom stroke
        bloom = QColor(base)
        bloom.setAlpha(a // 3)
        p.setPen(QPen(bloom, 4.0))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(QPointF(cx, cy), r_px, r_px)
        # Crisp inner frost ring
        crisp = QColor(base)
        crisp.setAlpha(a)
        p.setPen(QPen(crisp, 1.3))
        p.drawEllipse(QPointF(cx, cy), r_px, r_px)

    # Delicate frost-gold compass ticks around outer bezel
    t_out = fw * 0.472
    t_in_maj = fw * 0.448
    t_in_min = fw * 0.459
    for deg in range(0, 360, 10):
        rad = math.radians(deg)
        is_maj = (deg % 30 == 0)
        inn = t_in_maj if is_maj else t_in_min
        col = QColor(255, 214, 118, int((115 if is_maj else 62) * (1.0 - 0.45 * mb)))
        p.setPen(QPen(col, 1.2 if is_maj else 0.8))
        p.drawLine(
            QPointF(cx + t_out * math.cos(rad), cy - t_out * math.sin(rad)),
            QPointF(cx + inn * math.cos(rad), cy - inn * math.sin(rad)),
        )


def _paint_festive_hud_rings(
    p: QPainter,
    state: ChristmasOrbState,
    cx: float,
    cy: float,
    fw: float,
    C_cls: Any = None,
) -> None:
    """Layer 4: Evergreen wreath ring + 12 orbiting fairy lights, gold filigree, candy-cane scanners."""
    halo_val = max(20.0, min(220.0, state.halo.value))
    mb = state.muted_blend.value
    se = state.speech_energy.value
    tw = state.twinkle_phase
    pal = _christmas_orb_palette(C_cls)

    # 1. Outer Evergreen Wreath Ring (r = 0.438 * fw)
    wreath_r = fw * 0.438
    wreath_rect = QRectF(cx - wreath_r, cy - wreath_r, wreath_r * 2.0, wreath_r * 2.0)

    pine_outer = _lerp_qcol(QColor("#145a38"), QColor("#364152"), mb, int(195 - 50 * mb))
    pine_inner = _lerp_qcol(QColor("#248f5a"), QColor("#4a5568"), mb, int(170 - 40 * mb))
    p.setBrush(Qt.BrushStyle.NoBrush)

    pen_w = QPen(pine_outer, max(3.2, fw * 0.015))
    pen_w.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen_w)
    p.drawEllipse(wreath_rect)

    # Braided evergreen highlight arcs rotating slowly
    pen_hi = QPen(pine_inner, max(1.6, fw * 0.007))
    pen_hi.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen_hi)
    base_w = state.ring_angles[0]
    for k in range(6):
        start_deg = base_w + k * 60.0
        p.drawArc(wreath_rect, int(start_deg * 16), int(38 * 16))

    # Tiny glowing holly berry pairs tucked along the evergreen wreath
    berry_col = _lerp_qcol(QColor("#e63946"), QColor("#8f4a5a"), mb, int(220 * (1.0 - 0.35 * mb)))
    berry_hi = QColor(255, 195, 200, int(185 * (1.0 - 0.4 * mb)))
    p.setPen(Qt.PenStyle.NoPen)
    berry_sz = max(1.7, fw * 0.0078)
    for k in range(12):
        deg = state.fairy_orbit_deg + k * 30.0 + 15.0
        rad = math.radians(deg)
        bx = cx + math.cos(rad) * wreath_r
        by = cy + math.sin(rad) * wreath_r
        tx, ty = -math.sin(rad) * (berry_sz * 1.15), math.cos(rad) * (berry_sz * 1.15)
        for sign in (-1.0, 1.0):
            p.setBrush(QBrush(berry_col))
            p.drawEllipse(QPointF(bx + tx * sign, by + ty * sign), berry_sz, berry_sz)
            p.setBrush(QBrush(berry_hi))
            p.drawEllipse(
                QPointF(bx + tx * sign - berry_sz * 0.3, by + ty * sign - berry_sz * 0.3),
                berry_sz * 0.35,
                berry_sz * 0.35,
            )

    # 12 Orbiting Twinkling Christmas Fairy-Light Bulbs
    bulb_r = max(2.6, min(5.4, fw * 0.0155))
    for i in range(FAIRY_BULB_COUNT):
        deg = state.fairy_orbit_deg + i * (360.0 / FAIRY_BULB_COUNT)
        rad = math.radians(deg)
        bx = cx + math.cos(rad) * wreath_r
        by = cy + math.sin(rad) * wreath_r
        twinkle = 0.58 + 0.42 * math.sin(tw * 1.45 + i * 1.15)
        intensity = (0.55 + 0.65 * twinkle + 0.35 * se) * (1.0 - 0.62 * mb)
        col_hex = FAIRY_BULB_COLORS[i % len(FAIRY_BULB_COLORS)]
        draw_fairy_bulb(p, bx, by, bulb_r, col_hex, intensity=intensity)

    # 2. Mid Golden Filigree Arc Ring (r = 0.378 * fw)
    mid_r = fw * 0.378
    mid_rect = QRectF(cx - mid_r, cy - mid_r, mid_r * 2.0, mid_r * 2.0)
    gold_a = max(40, min(235, int(halo_val * 1.08 * (1.0 - 0.45 * mb))))
    gold_col = _lerp_qcol(QColor("#ffd166"), QColor("#8f7a88"), mb, gold_a)
    pen_gold = QPen(gold_col, max(1.8, fw * 0.0082))
    pen_gold.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen_gold)
    p.setBrush(Qt.BrushStyle.NoBrush)

    base_m = state.ring_angles[1]
    for k in range(4):
        a0 = base_m + k * 90.0
        p.drawArc(mid_rect, int(a0 * 16), int(58 * 16))
        # Tiny filigree pearl dots at arc ends
        for end_deg in (a0, a0 + 58.0):
            er = math.radians(-end_deg)
            p.save()
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QBrush(QColor(255, 246, 212, min(255, gold_a + 20))))
            p.drawEllipse(
                QPointF(cx + math.cos(er) * mid_r, cy + math.sin(er) * mid_r),
                max(1.4, fw * 0.006),
                max(1.4, fw * 0.006),
            )
            p.restore()

    # 3. Inner Candy-Cane Scanner Arcs (r = 0.326 * fw)
    sc_r = fw * 0.326
    sc_rect = QRectF(cx - sc_r, cy - sc_r, sc_r * 2.0, sc_r * 2.0)
    span_deg = 52.0 + 30.0 * se
    sc_a = min(255, int((halo_val * 1.35 + 45.0) * (1.0 - 0.45 * mb)))
    seg_w = max(2.2, fw * 0.010)

    # Primary scanner: alternating festive & frosty-white candy-cane segments
    n_segs = 8
    seg_span = span_deg / n_segs
    for s in range(n_segs):
        a0 = state.scan_angle + s * seg_span
        fade = 0.35 + 0.65 * (s / max(1, n_segs - 1))
        seg_col = pal["scanner_a"] if (s % 2 == 0) else pal["scanner_b"]
        seg_col = _lerp_qcol(seg_col, QColor("#a06678"), mb, int(sc_a * fade))  # type: ignore[arg-type]
        pen_sc = QPen(seg_col, seg_w)
        pen_sc.setCapStyle(Qt.PenCapStyle.RoundCap)
        p.setPen(pen_sc)
        p.drawArc(sc_rect, int(a0 * 16), int((seg_span * 0.72) * 16))

    # Counter-rotating secondary frost-gold scanner arc
    sec_col = _lerp_qcol(QColor("#ffd166"), QColor("#7a6875"), mb, int(sc_a * 0.68))
    pen_sc2 = QPen(sec_col, max(1.4, fw * 0.006))
    pen_sc2.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen_sc2)
    p.drawArc(sc_rect, int(state.scan_angle2 * 16), int((span_deg * 0.85) * 16))


def _paint_snow_globe_core(
    p: QPainter,
    state: ChristmasOrbState,
    cx: float,
    cy: float,
    fw: float,
    face_px: QPixmap | None,
    assistant_name: str,
    C_cls: Any = None,
) -> float:
    """Layer 5a: Christmas Snow-Globe Glass Sphere, swirling interior flakes, specular dome, ornament cap & star.

    Returns the effective `orb_r` used.
    """
    scale = max(0.88, min(1.18, state.scale.value))
    orb_r = fw * 0.258 * scale
    mb = state.muted_blend.value
    se = state.speech_energy.value
    pal = _christmas_orb_palette(C_cls)
    gold_hex = str(pal["gold_hex"])
    orb_rect = QRectF(cx - orb_r, cy - orb_r, orb_r * 2.0, orb_r * 2.0)

    # Outer warm drop shadow / ambient glow rim
    rim_halo = QRadialGradient(cx, cy, orb_r * 1.18)
    rim_c = _lerp_qcol(pal["bezel_mid"], QColor("#8f4a5a"), mb)  # type: ignore[arg-type]
    rim_c.setAlpha(int(88 + 62 * se))
    rim_halo.setColorAt(0.75, rim_c)
    rim_halo.setColorAt(1.0, QColor(rim_c.red(), rim_c.green(), rim_c.blue(), 0))
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(QBrush(rim_halo))
    p.drawEllipse(QPointF(cx, cy), orb_r * 1.18, orb_r * 1.18)

    # Clip to circular glass globe interior
    p.save()
    clip_path = QPainterPath()
    clip_path.addEllipse(orb_rect)
    p.setClipPath(clip_path)

    if face_px is not None and not face_px.isNull():
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
        p.drawPixmap(orb_rect, face_px, _center_crop_square_rect(face_px))
        # Subtle festive glass rim tint over face
        tint = QRadialGradient(cx, cy, orb_r)
        tint.setColorAt(0.0, QColor(255, 225, 150, int(14 + 16 * se)))
        tint.setColorAt(0.76, QColor(180, 24, 52, int(24 + 18 * mb)))
        tint.setColorAt(1.0, QColor(20, 8, 16, 125))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(tint))
        p.drawEllipse(orb_rect)
    else:
        # Deep glowing glass snow-globe interior harmonized with active preset
        grad = QRadialGradient(cx - orb_r * 0.22, cy - orb_r * 0.22, orb_r * 1.32)
        c_core = _lerp_qcol(pal["globe_core"], QColor("#9a5b6c"), mb)  # type: ignore[arg-type]
        c_mid = _lerp_qcol(pal["globe_mid"], QColor("#5d2638"), mb)    # type: ignore[arg-type]
        c_deep = _lerp_qcol(pal["globe_deep"], QColor("#24111d"), mb)  # type: ignore[arg-type]
        c_edge = _lerp_qcol(pal["globe_edge"], QColor("#110912"), mb)  # type: ignore[arg-type]

        grad.setColorAt(0.0, c_core)
        grad.setColorAt(0.32, c_mid)
        grad.setColorAt(0.76, c_deep)
        grad.setColorAt(1.0, c_edge)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(grad))
        p.drawEllipse(orb_rect)

        # Subtle inner festive snow-globe aurora & golden shimmer ring
        inner_glow = QRadialGradient(cx, cy + orb_r * 0.42, orb_r * 0.85)
        inner_glow.setColorAt(0.0, QColor(165, 232, 255, int(44 + 26 * se)))
        inner_glow.setColorAt(0.55, QColor(255, 209, 102, int(24 + 22 * se)))
        inner_glow.setColorAt(1.0, QColor(255, 209, 102, 0))
        p.setBrush(QBrush(inner_glow))
        p.drawEllipse(orb_rect)

        # Subtle crystalline filigree rings inside the glass
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.setPen(QPen(QColor(255, 234, 175, int(48 + 38 * se)), 0.9))
        p.drawEllipse(QPointF(cx, cy), orb_r * 0.72, orb_r * 0.72)

    # Swirling miniature snow-globe flakes inside the sphere
    t = state.elapsed
    for fl in state.globe_flakes:
        fx = cx + fl["nx"] * orb_r * 0.94
        fy = cy + fl["ny"] * orb_r * 0.94
        shimmer = 0.55 + 0.45 * math.sin(t * 3.8 + fl["phase"])
        alpha = int((110 + 130 * shimmer) * fl["z"] * (1.0 - 0.35 * mb))
        sz = fl["size"] * (fw / 340.0)
        sz = max(0.9, min(3.4, sz))
        col = QColor(255, 236, 175, alpha) if fl["gold"] > 0.5 else QColor(238, 250, 255, alpha)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(col))
        p.drawEllipse(QPointF(fx, fy), sz, sz)
        if shimmer > 0.85 and sz > 1.7:
            p.setPen(QPen(QColor(255, 255, 255, int(alpha * 0.7)), 0.65))
            p.drawLine(QPointF(fx - sz * 1.9, fy), QPointF(fx + sz * 1.9, fy))
            p.drawLine(QPointF(fx, fy - sz * 1.9), QPointF(fx, fy + sz * 1.9))

    # Assistant name centered cleanly when no custom face pixmap
    if face_px is None or face_px.isNull():
        font_pt = max(9, min(16, int(round(orb_r * 0.195))))
        font = _fit_orb_font(p, "Segoe UI", font_pt, 7, orb_r * 1.72, assistant_name or "", 114.0)
        eff_pt = max(7, font.pointSize())
        txt_rect = QRectF(cx - orb_r * 0.92, cy - eff_pt * 1.15, orb_r * 1.84, eff_pt * 2.3)
        # Soft drop shadow
        p.setPen(QPen(QColor(18, 4, 10, 175), 1))
        p.drawText(txt_rect.translated(0.0, 1.4), Qt.AlignmentFlag.AlignCenter, assistant_name)
        # Crisp warm gold-white title
        name_col = _lerp_qcol(QColor("#fff6da"), QColor("#d8c2cc"), mb, 245)
        p.setPen(QPen(name_col, 1))
        p.drawText(txt_rect, Qt.AlignmentFlag.AlignCenter, assistant_name)

    # Curved white glass dome specular highlight (upper-left glossy crescent)
    spec_path = QPainterPath()
    spec_rect = QRectF(
        cx - orb_r * 0.78,
        cy - orb_r * 0.82,
        orb_r * 1.28,
        orb_r * 0.82,
    )
    spec_path.addEllipse(spec_rect)
    spec_grad = QLinearGradient(cx - orb_r * 0.5, cy - orb_r * 0.86, cx + orb_r * 0.15, cy - orb_r * 0.05)
    spec_grad.setColorAt(0.0, QColor(255, 255, 255, 132))
    spec_grad.setColorAt(0.42, QColor(255, 250, 240, 48))
    spec_grad.setColorAt(1.0, QColor(255, 255, 255, 0))
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(QBrush(spec_grad))
    p.drawPath(spec_path)

    # Crisp glass specular rim arc on upper-left edge
    arc_rect = QRectF(cx - orb_r * 0.88, cy - orb_r * 0.88, orb_r * 1.76, orb_r * 1.76)
    spec_pen = QPen(QColor(255, 255, 255, 165), max(1.8, orb_r * 0.042))
    spec_pen.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(spec_pen)
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawArc(arc_rect, int(112 * 16), int(48 * 16))

    # Subtle icy caustic bounce light at bottom rim
    caustic_pen = QPen(QColor(175, 235, 255, 72), max(1.4, orb_r * 0.032))
    caustic_pen.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(caustic_pen)
    p.drawArc(arc_rect, int(245 * 16), int(55 * 16))

    p.restore()  # End glass clip

    # Frosted Gold Metallic Bezel framing the snow-globe
    bezel_grad = QLinearGradient(cx - orb_r, cy - orb_r, cx + orb_r, cy + orb_r)
    bezel_grad.setColorAt(0.0, _lerp_qcol(pal["bezel_hi"], QColor("#bfa8b4"), mb))   # type: ignore[arg-type]
    bezel_grad.setColorAt(0.35, _lerp_qcol(pal["bezel_mid"], QColor("#8f6f7e"), mb))  # type: ignore[arg-type]
    bezel_grad.setColorAt(0.70, _lerp_qcol(pal["bezel_lo"], QColor("#5d4854"), mb))   # type: ignore[arg-type]
    bezel_grad.setColorAt(1.0, _lerp_qcol(QColor("#ffe6a3"), QColor("#9a7f8c"), mb))
    p.setPen(QPen(QBrush(bezel_grad), max(2.2, fw * 0.0095)))
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawEllipse(orb_rect)

    # Metallic Gold Ornament Cap crowning the top of the orb
    cap_w = max(20.0, orb_r * 0.44)
    cap_h = max(10.0, orb_r * 0.21)
    cap_top_y = cy - orb_r - cap_h * 0.70
    cap_glow = (0.85 + 0.45 * se) * (1.0 - 0.35 * mb)
    draw_ornament_cap(
        p,
        cx,
        cap_top_y,
        cap_w,
        cap_h,
        gold_color=gold_hex,
        glow=cap_glow,
    )

    # Glowing Christmas Star floating gracefully above the ornament cap
    star_outer = max(9.0, orb_r * 0.23) * (1.0 + 0.08 * math.sin(state.star_pulse_phase) + 0.08 * se)
    star_inner = star_outer * 0.43
    star_cy = cap_top_y - cap_h * 0.92 - star_outer * 0.55
    star_rot = math.sin(state.elapsed * 1.1) * 7.5
    star_glow = (0.90 + 0.55 * se + 0.18 * math.sin(state.star_pulse_phase)) * (1.0 - 0.55 * mb)
    draw_christmas_star(
        p,
        cx,
        star_cy,
        star_outer,
        star_inner,
        rotation_deg=star_rot,
        color=gold_hex,
        glow=star_glow,
    )

    return orb_r


def _paint_festive_corner_brackets(
    p: QPainter,
    state: ChristmasOrbState,
    cx: float,
    cy: float,
    fw: float,
    W: float,
    H: float,
) -> None:
    """Layer 5b: Frosted-gold HUD corner brackets accented with Holly Clusters."""
    mb = state.muted_blend.value
    half_x = min(W * 0.5 - 12.0, fw * 0.50)
    half_y = min(H * 0.5 - 12.0, fw * 0.48)
    hl, hr = cx - half_x, cx + half_x
    ht, hb = max(12.0, cy - half_y), min(H - 64.0, cy + half_y)
    bl = max(14.0, min(26.0, fw * 0.072))

    bracket_col = _lerp_qcol(QColor("#ffd166"), QColor("#8a6875"), mb, 195)
    pen = QPen(bracket_col, 1.8)
    pen.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen)
    for bx, by, dx, dy in (
        (hl, ht, 1.0, 1.0),
        (hr, ht, -1.0, 1.0),
        (hl, hb, 1.0, -1.0),
        (hr, hb, -1.0, -1.0),
    ):
        p.drawLine(QPointF(bx, by), QPointF(bx + dx * bl, by))
        p.drawLine(QPointF(bx, by), QPointF(bx, by + dy * bl))

    # Holly clusters accenting top-left and top-right HUD corners
    holly_scale = max(0.55, min(1.05, fw / 340.0))
    holly_alpha = int(235 * (1.0 - 0.35 * mb))
    draw_holly_cluster(p, hl + 4.0, ht + 4.0, scale=holly_scale, rotation_deg=38.0, alpha=holly_alpha)
    draw_holly_cluster(p, hr - 4.0, ht + 4.0, scale=holly_scale, rotation_deg=142.0, alpha=holly_alpha)

    # Subtle crystalline frost rosettes on bottom corners
    flake_r = max(5.0, min(8.5, fw * 0.022))
    flake_rot = state.elapsed * 8.0
    draw_snowflake(p, hl + 4.0, hb - 4.0, flake_r, flake_rot, alpha=int(145 * (1.0 - 0.4 * mb)), color="#b8eeff", detail=1)
    draw_snowflake(p, hr - 4.0, hb - 4.0, flake_r, -flake_rot, alpha=int(145 * (1.0 - 0.4 * mb)), color="#b8eeff", detail=1)


def _paint_stardust(
    p: QPainter,
    state: ChristmasOrbState,
    cx: float,
    cy: float,
    fw: float,
    christmas_mode: bool,
    C_cls: Any,
) -> None:
    """Layer 6: Radiating golden stardust & frost sparkles."""
    t = state.elapsed
    pri_col = _qcol(_c_attr(C_cls, "PRI", "#00d4ff"))
    for pt in state.stardust:
        px = cx + pt["nx"] * fw
        py = cy + pt["ny"] * fw
        life = max(0.0, min(1.0, pt["life"]))
        tw = 0.65 + 0.35 * math.sin(t * 7.0 + pt["twinkle"])
        a = int(235 * life * tw)
        if a <= 2:
            continue
        r = pt["size"] * (0.55 + 0.55 * life)

        if christmas_mode:
            base = QColor("#ffd166") if pt["kind"] > 0.5 else QColor("#bceeff")
        else:
            base = pri_col

        glow = QRadialGradient(px, py, r * 2.4)
        c0 = QColor(255, 255, 245, a)
        c1 = QColor(base.red(), base.green(), base.blue(), int(a * 0.65))
        c2 = QColor(base.red(), base.green(), base.blue(), 0)
        glow.setColorAt(0.0, c0)
        glow.setColorAt(0.45, c1)
        glow.setColorAt(1.0, c2)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(glow))
        p.drawEllipse(QPointF(px, py), r * 2.4, r * 2.4)

        if christmas_mode and r > 1.8:
            p.setPen(QPen(QColor(255, 250, 225, int(a * 0.78)), 0.75))
            gl = r * 2.1
            p.drawLine(QPointF(px - gl, py), QPointF(px + gl, py))
            p.drawLine(QPointF(px, py - gl), QPointF(px, py + gl))


def _paint_status_and_waveform(
    p: QPainter,
    state: ChristmasOrbState,
    W: float,
    sy: float,
    C_cls: Any,
    speaking: bool,
    muted: bool,
    hud_state: str,
    christmas_mode: bool,
) -> None:
    """Layer 7: Crisp status pill badge + silky-smooth rounded-cap gradient waveform."""
    st_upper = (hud_state or "READY").upper()
    pulse = 0.62 + 0.38 * math.sin(state.badge_pulse_phase)

    if christmas_mode:
        if muted:
            txt = "⊘  MUTED"
            accent = QColor("#ff5c7c")
        elif speaking:
            txt = "★  SPEAKING"
            accent = QColor("#ffd166")
        elif st_upper == "THINKING":
            txt = "✦  THINKING"
            accent = QColor("#7ee8ff")
        elif st_upper == "PROCESSING":
            txt = "✦  PROCESSING"
            accent = QColor("#ffd166")
        elif st_upper == "LISTENING":
            txt = "❄  LISTENING"
            accent = QColor("#4ee89e")
        else:
            txt = f"❄  {st_upper}"
            accent = QColor("#a8e8ff")
    else:
        if muted:
            txt = "⊘  MUTED"
            accent = _qcol(_c_attr(C_cls, "MUTED_C", "#ff3366"))
        elif speaking:
            txt = "●  SPEAKING"
            accent = _qcol(_c_attr(C_cls, "ACC", "#ff6b00"))
        elif st_upper == "THINKING":
            txt = "◈  THINKING"
            accent = _qcol(_c_attr(C_cls, "ACC2", "#ffcc00"))
        elif st_upper == "PROCESSING":
            txt = "▷  PROCESSING"
            accent = _qcol(_c_attr(C_cls, "ACC2", "#ffcc00"))
        elif st_upper == "LISTENING":
            txt = "●  LISTENING"
            accent = _qcol(_c_attr(C_cls, "GREEN", "#00ff88"))
        else:
            txt = f"●  {st_upper}"
            accent = _qcol(_c_attr(C_cls, "PRI", "#00d4ff"))

    # Status pill badge
    badge_h = 22.0
    font = QFont("Segoe UI" if christmas_mode else "Courier New", 10, QFont.Weight.Bold)
    font.setLetterSpacing(QFont.SpacingType.PercentageSpacing, 108.0)
    p.setFont(font)
    fm = p.fontMetrics()
    text_w = float(fm.horizontalAdvance(txt))
    pill_w = min(W - 24.0, max(124.0, text_w + 30.0))
    pill_rect = QRectF((W - pill_w) * 0.5, sy, pill_w, badge_h)

    pill_bg = QColor(10, 24, 40, 178) if christmas_mode else _qcol(_c_attr(C_cls, "PANEL", "#010d14"), 190)
    border_c = QColor(accent.red(), accent.green(), accent.blue(), int(115 + 95 * pulse))
    p.setBrush(QBrush(pill_bg))
    p.setPen(QPen(border_c, 1.15))
    p.drawRoundedRect(pill_rect, badge_h * 0.5, badge_h * 0.5)

    text_c = QColor(accent.red(), accent.green(), accent.blue(), int(195 + 60 * pulse))
    p.setPen(QPen(text_c, 1))
    p.drawText(pill_rect, Qt.AlignmentFlag.AlignCenter, txt)

    # Silky-smooth 36-bar rounded-cap gradient waveform
    wy_mid = sy + badge_h + 15.0
    n_bars = len(state.waveform_bars)
    if n_bars <= 0:
        return
    max_wf_w = max(140.0, min(324.0, W - 36.0))
    step_x = max_wf_w / n_bars
    bar_w = max(2.6, min(5.4, step_x * 0.62))
    wx0 = (W - n_bars * step_x) * 0.5 + (step_x - bar_w) * 0.5

    se = state.speech_energy.value
    mb = state.muted_blend.value
    tb = state.thinking_blend.value

    for i, bar in enumerate(state.waveform_bars):
        hgt = max(2.2, min(22.0, bar.value))
        bx = wx0 + i * step_x
        top_y = wy_mid - hgt * 0.5
        rect = QRectF(bx, top_y, bar_w, hgt)

        if christmas_mode:
            if mb > 0.65:
                c_top = QColor("#8f5666")
                c_bot = QColor("#563240")
            else:
                # Festive warm gold/crimson when speaking, emerald/ice when listening
                c_speak_top = QColor("#fff3c4")
                c_speak_mid = QColor("#ffd166")
                c_speak_bot = QColor("#e63946")

                c_idle_top = QColor("#a8eeff")
                c_idle_mid = QColor("#4ee89e")
                c_idle_bot = QColor("#1e7a56")

                c_think_top = QColor("#fff3c4")
                c_think_mid = QColor("#7ee8ff")
                c_think_bot = QColor("#2a6f97")

                base_top = _lerp_qcol(c_idle_top, c_think_top, tb)
                base_mid = _lerp_qcol(c_idle_mid, c_think_mid, tb)
                base_bot = _lerp_qcol(c_idle_bot, c_think_bot, tb)

                c_top = _lerp_qcol(base_top, c_speak_top, se)
                c_mid = _lerp_qcol(base_mid, c_speak_mid, se)
                c_bot = _lerp_qcol(base_bot, c_speak_bot, se)

                c_top = _lerp_qcol(c_top, QColor("#8f5666"), mb)
                c_mid = _lerp_qcol(c_mid, QColor("#6e4050"), mb)
                c_bot = _lerp_qcol(c_bot, QColor("#4c2b38"), mb)

                grad = QLinearGradient(bx, top_y, bx, top_y + hgt)
                grad.setColorAt(0.0, c_top)
                grad.setColorAt(0.48, c_mid)
                grad.setColorAt(1.0, c_bot)
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(QBrush(grad))
                p.drawRoundedRect(rect, bar_w * 0.5, bar_w * 0.5)
                continue

            grad = QLinearGradient(bx, top_y, bx, top_y + hgt)
            grad.setColorAt(0.0, c_top)
            grad.setColorAt(1.0, c_bot)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QBrush(grad))
            p.drawRoundedRect(rect, bar_w * 0.5, bar_w * 0.5)
        else:
            pri = _qcol(_c_attr(C_cls, "PRI", "#00d4ff"))
            pri_dim = _qcol(_c_attr(C_cls, "PRI_DIM", "#007a99"))
            acc = _qcol(_c_attr(C_cls, "ACC", "#ff6b00"))
            mut = _qcol(_c_attr(C_cls, "MUTED_C", "#ff3366"))

            c_hi = _lerp_qcol(pri, acc, se * 0.35)
            c_lo = pri_dim
            c_hi = _lerp_qcol(c_hi, mut, mb)
            c_lo = _lerp_qcol(c_lo, mut.darker(150), mb)

            grad = QLinearGradient(bx, top_y, bx, top_y + hgt)
            grad.setColorAt(0.0, c_hi)
            grad.setColorAt(1.0, c_lo)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QBrush(grad))
            p.drawRoundedRect(rect, bar_w * 0.5, bar_w * 0.5)


# ---------------------------------------------------------------------------
# Painting Helpers — Upgraded Smooth Classic Mode
# ---------------------------------------------------------------------------

def _paint_classic_hud(
    p: QPainter,
    state: ChristmasOrbState,
    W: float,
    H: float,
    cx: float,
    cy: float,
    fw: float,
    sy: float,
    C_cls: Any,
    face_px: QPixmap | None,
    assistant_name: str,
    speaking: bool,
    muted: bool,
    hud_state: str,
) -> None:
    """Butter-smooth upgraded Classic JARVIS HUD using the same springs & waveform."""
    bg = _qcol(_c_attr(C_cls, "BG", "#00060a"))
    pri = _qcol(_c_attr(C_cls, "PRI", "#00d4ff"))
    pri_gho = _qcol(_c_attr(C_cls, "PRI_GHO", "#001f2e"))
    acc = _qcol(_c_attr(C_cls, "ACC", "#ff6b00"))
    mut = _qcol(_c_attr(C_cls, "MUTED_C", "#ff3366"))

    mb = state.muted_blend.value
    se = state.speech_energy.value
    halo_val = max(12.0, min(220.0, state.halo.value))
    active_col = _lerp_qcol(pri, mut, mb)

    p.fillRect(QRectF(0.0, 0.0, W, H), bg)

    # Subtle grid dots
    p.setPen(QPen(pri_gho, 1))
    step = 48
    for gx in range(0, int(W), step):
        for gy in range(0, int(H), step):
            p.drawPoint(gx, gy)

    # Smooth radial glow halo
    r_halo = fw * 0.48
    halo_grad = QRadialGradient(cx, cy, r_halo)
    h0 = QColor(active_col)
    h0.setAlpha(min(255, int(halo_val * 0.45)))
    h1 = QColor(active_col)
    h1.setAlpha(min(255, int(halo_val * 0.14)))
    h2 = QColor(active_col)
    h2.setAlpha(0)
    halo_grad.setColorAt(0.0, h0)
    halo_grad.setColorAt(0.55, h1)
    halo_grad.setColorAt(1.0, h2)
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(QBrush(halo_grad))
    p.drawEllipse(QPointF(cx, cy), r_halo, r_halo)

    # Smooth pulse rings
    p.setBrush(Qt.BrushStyle.NoBrush)
    for pr in state.pulse_rings:
        r_px = fw * pr["r"]
        frac = max(0.0, min(1.0, 1.0 - (pr["r"] - 0.26) / 0.50))
        c = QColor(active_col)
        c.setAlpha(int(190 * frac))
        p.setPen(QPen(c, 1.5))
        p.drawEllipse(QPointF(cx, cy), r_px, r_px)

    # Spinning segmented arc rings
    ring_specs = ((0.44, 2.8, 112, 76), (0.37, 2.0, 78, 54), (0.31, 1.3, 56, 40))
    for idx, (r_frac, pen_w, arc_l, gap) in enumerate(ring_specs):
        ring_r = fw * r_frac
        base = state.ring_angles[idx]
        c = QColor(active_col)
        c.setAlpha(max(20, min(255, int(halo_val * (1.0 - idx * 0.18)))))
        pen = QPen(c, pen_w)
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        p.setPen(pen)
        rect = QRectF(cx - ring_r, cy - ring_r, ring_r * 2.0, ring_r * 2.0)
        ang = base
        while ang < base + 360.0:
            p.drawArc(rect, int(ang * 16), int(arc_l * 16))
            ang += arc_l + gap

    # Dual smooth scanners
    sr = fw * 0.465
    srect = QRectF(cx - sr, cy - sr, sr * 2.0, sr * 2.0)
    ex = 46.0 + 32.0 * se
    sc1 = QColor(active_col)
    sc1.setAlpha(min(255, int(halo_val * 1.45)))
    pen1 = QPen(sc1, 2.4)
    pen1.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen1)
    p.drawArc(srect, int(state.scan_angle * 16), int(ex * 16))

    sc2 = QColor(acc)
    sc2.setAlpha(min(255, int(halo_val * 0.85)))
    pen2 = QPen(sc2, 1.5)
    pen2.setCapStyle(Qt.PenCapStyle.RoundCap)
    p.setPen(pen2)
    p.drawArc(srect, int(state.scan_angle2 * 16), int(ex * 16))

    # Compass tick marks & crosshair
    t_out, t_in = fw * 0.462, fw * 0.440
    p.setPen(QPen(QColor(active_col.red(), active_col.green(), active_col.blue(), 130), 1.0))
    for deg in range(0, 360, 10):
        rad = math.radians(deg)
        inn = t_in if deg % 30 == 0 else t_in + 5.0
        p.drawLine(
            QPointF(cx + t_out * math.cos(rad), cy - t_out * math.sin(rad)),
            QPointF(cx + inn * math.cos(rad), cy - inn * math.sin(rad)),
        )

    ch_r, gap_h = fw * 0.475, fw * 0.16
    p.setPen(QPen(QColor(active_col.red(), active_col.green(), active_col.blue(), int(halo_val * 0.45)), 1.0))
    p.drawLine(QPointF(cx - ch_r, cy), QPointF(cx - gap_h, cy))
    p.drawLine(QPointF(cx + gap_h, cy), QPointF(cx + ch_r, cy))
    p.drawLine(QPointF(cx, cy - ch_r), QPointF(cx, cy - gap_h))
    p.drawLine(QPointF(cx, cy + gap_h), QPointF(cx, cy + ch_r))

    # Corner brackets
    half_x = min(W * 0.5 - 12.0, fw * 0.49)
    half_y = min(H * 0.5 - 12.0, fw * 0.47)
    hl, hr = cx - half_x, cx + half_x
    ht, hb = max(12.0, cy - half_y), min(H - 64.0, cy + half_y)
    bl = max(14.0, min(24.0, fw * 0.068))
    p.setPen(QPen(QColor(active_col.red(), active_col.green(), active_col.blue(), 205), 2.0))
    for bx, by, dx, dy in ((hl, ht, 1, 1), (hr, ht, -1, 1), (hl, hb, 1, -1), (hr, hb, -1, -1)):
        p.drawLine(QPointF(bx, by), QPointF(bx + dx * bl, by))
        p.drawLine(QPointF(bx, by), QPointF(bx, by + dy * bl))

    # Core orb or face_px
    scale = max(0.88, min(1.18, state.scale.value))
    orb_r = fw * 0.265 * scale
    orb_rect = QRectF(cx - orb_r, cy - orb_r, orb_r * 2.0, orb_r * 2.0)

    if face_px is not None and not face_px.isNull():
        p.save()
        clip = QPainterPath()
        clip.addEllipse(orb_rect)
        p.setClipPath(clip)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
        p.drawPixmap(orb_rect, face_px, _center_crop_square_rect(face_px))
        p.restore()
        p.setPen(QPen(QColor(active_col.red(), active_col.green(), active_col.blue(), 190), 1.8))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(orb_rect)
    else:
        og = QRadialGradient(cx, cy, orb_r)
        c_mid = _lerp_qcol(QColor(0, 88, 148), QColor(150, 16, 48), mb)
        c_hi = _lerp_qcol(QColor(70, 210, 255), QColor(235, 65, 105), mb)
        og.setColorAt(0.0, QColor(c_hi.red(), c_hi.green(), c_hi.blue(), min(255, int(halo_val * 1.15))))
        og.setColorAt(0.65, QColor(c_mid.red(), c_mid.green(), c_mid.blue(), min(255, int(halo_val * 0.85))))
        og.setColorAt(1.0, QColor(c_mid.red() // 4, c_mid.green() // 4, c_mid.blue() // 4, 40))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QBrush(og))
        p.drawEllipse(orb_rect)

        font_pt = max(9, min(14, int(round(orb_r * 0.19))))
        p.setPen(QPen(QColor(active_col.red(), active_col.green(), active_col.blue(), min(255, int(halo_val * 2.0))), 1))
        font = _fit_orb_font(p, "Courier New", font_pt, 7, orb_r * 1.68, assistant_name or "", 104.0)
        eff_pt = max(7, font.pointSize())
        p.drawText(
            QRectF(cx - orb_r * 0.9, cy - eff_pt * 1.2, orb_r * 1.8, eff_pt * 2.4),
            Qt.AlignmentFlag.AlignCenter,
            assistant_name,
        )

    _paint_stardust(p, state, cx, cy, fw, christmas_mode=False, C_cls=C_cls)
    _paint_status_and_waveform(
        p, state, W, sy, C_cls, speaking, muted, hud_state, christmas_mode=False
    )


# ---------------------------------------------------------------------------
# Public Paint Entrypoint
# ---------------------------------------------------------------------------

def paint_christmas_orb(
    painter: QPainter,
    state: ChristmasOrbState,
    width: int | float,
    height: int | float,
    C_cls: Any,
    face_px: QPixmap | None,
    assistant_name: str,
    speaking: bool,
    muted: bool,
    hud_state: str,
    christmas_mode: bool = True,
) -> None:
    """Render the JARVIS Orb canvas in either Christmas Snow-Globe or upgraded Classic mode.

    Preserves painter state (`save()`/`restore()`) and adapts cleanly to any widget
    aspect ratio without overlapping the ornament star, orb rings, status badge, or waveform.
    """
    W, H = float(width), float(height)
    if not (math.isfinite(W) and math.isfinite(H)) or W < 10.0 or H < 10.0:
        return

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.TextAntialiasing, True)

        # Aspect-ratio-safe responsive layout: reserve clean headroom for star & footer for badge/waveform
        bottom_reserve = max(62.0, min(86.0, H * 0.21))
        top_reserve = max(14.0, min(28.0, H * 0.05))
        avail_h = max(min(120.0, H * 0.65), H - bottom_reserve - top_reserve)
        avail_w = max(min(120.0, W * 0.80), W - 26.0)
        fw = min(avail_w, avail_h)

        cx = W * 0.5
        cy = top_reserve + avail_h * (0.53 if christmas_mode else 0.50)

        # Anchor status badge right below outer HUD ring, guaranteed inside widget height
        min_sy = cy + fw * 0.475 + 6.0
        max_sy = max(0.0, H - 56.0)
        sy = min(max_sy, min_sy)

        if not christmas_mode:
            _paint_classic_hud(
                painter,
                state,
                W,
                H,
                cx,
                cy,
                fw,
                sy,
                C_cls,
                face_px,
                assistant_name,
                speaking,
                muted,
                hud_state,
            )
            return

        # 1. Deep starry winter midnight gradient + Aurora Borealis + twinkling stars
        _paint_winter_sky_and_aurora(painter, state, W, H, C_cls)

        # 2. Falling crystalline background snow + subtle bottom snowdrift
        if state.snow_sim is not None and hasattr(state.snow_sim, "render"):
            try:
                state.snow_sim.render(painter, int(W), int(H), include_drift=True, opacity=0.82)
            except Exception:
                pass

        # 3. Luminous festive radial glow halo + frost pulse rings + compass ticks
        _paint_festive_halo_and_pulses(painter, state, cx, cy, fw, C_cls=C_cls)

        # 4. Spinning festive HUD rings + 12 orbiting twinkling fairy lights + candy-cane scanners
        _paint_festive_hud_rings(painter, state, cx, cy, fw, C_cls=C_cls)

        # 5. Christmas Snow-Globe Core Orb + Ornament Cap + Star + Holly Corner Brackets
        _paint_snow_globe_core(painter, state, cx, cy, fw, face_px, assistant_name, C_cls=C_cls)
        _paint_festive_corner_brackets(painter, state, cx, cy, fw, W, H)

        # 6. Radiating golden stardust & frost particles
        _paint_stardust(painter, state, cx, cy, fw, christmas_mode=True, C_cls=C_cls)

        # 7. Crisp festive status badge + silky-smooth rounded-cap gradient waveform
        _paint_status_and_waveform(
            painter,
            state,
            W,
            sy,
            C_cls,
            speaking,
            muted,
            hud_state,
            christmas_mode=True,
        )
    finally:
        painter.restore()


__all__ = [
    "ChristmasOrbState",
    "step_christmas_orb",
    "paint_christmas_orb",
    "WAVEFORM_BAR_COUNT",
    "FAIRY_BULB_COUNT",
    "FAIRY_BULB_COLORS",
]
