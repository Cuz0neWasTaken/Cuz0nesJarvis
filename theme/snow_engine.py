"""Ultra-smooth 60fps multi-layer snow physics engine & festive garland widgets.

Provides:
- ``SnowParticle``: Slotted lightweight particle across 3 parallax depth layers.
- ``SnowSimulation``: Delta-time snowfall simulation with sinusoidal wind gusts,
  snow-globe vortex impulses, optional bottom snowdrift, and cached crystalline
  snowflake rendering via ``theme.christmas_assets``.
- ``SnowOverlay``: Full-window click-through transparent PyQt6 snow overlay.
- ``ChristmasGarlandBar``: 18px draped evergreen & twinkling fairy-light banner.
"""

from __future__ import annotations

import math
import random
import time
from typing import Any, Optional

from PyQt6.QtCore import QEvent, QObject, QPointF, QRectF, Qt, QTimer
from PyQt6.QtGui import (
    QBrush,
    QColor,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QRadialGradient,
)
from PyQt6.QtWidgets import QSizePolicy, QWidget

__all__ = [
    "SnowParticle",
    "SnowSimulation",
    "SnowOverlay",
    "ChristmasGarlandBar",
]

# Festive palette constants
_SNOW_TINTS: tuple[str, ...] = (
    "#f2fbff",
    "#e8f8ff",
    "#d8f1ff",
    "#fff9ee",
    "#dff6ff",
)

_GARLAND_BULB_COLORS: tuple[str, ...] = (
    "#ffd166",  # warm gold
    "#ff4d5e",  # crimson
    "#2ee68a",  # emerald
    "#7dd3fc",  # ice blue
    "#ff9f43",  # warm amber
)

_ASSETS_MOD: Any = None
_ASSETS_TRIED: bool = False


def _get_christmas_assets() -> Any:
    """Lazily load ``theme.christmas_assets`` with graceful fallback."""
    global _ASSETS_MOD, _ASSETS_TRIED
    if _ASSETS_MOD is not None:
        return _ASSETS_MOD
    if _ASSETS_TRIED:
        return None
    try:
        from . import christmas_assets as mod

        _ASSETS_MOD = mod
        return _ASSETS_MOD
    except Exception:
        try:
            import christmas_assets as mod  # type: ignore[import-not-found]

            _ASSETS_MOD = mod
            return _ASSETS_MOD
        except Exception:
            _ASSETS_TRIED = True
            return None


def _clamp(val: float, lo: float, hi: float) -> float:
    if math.isnan(val):
        return lo
    return lo if val < lo else (hi if val > hi else val)


def _safe_qcolor(color: Any, fallback: str = "#e8f8ff") -> QColor:
    if isinstance(color, QColor):
        col = QColor(color)
    elif isinstance(color, str) and color:
        col = QColor(color)
    else:
        col = QColor(fallback)
    return col if col.isValid() else QColor(fallback)


def _fallback_draw_snowflake(
    painter: QPainter,
    x: float,
    y: float,
    radius: float,
    rotation_deg: float,
    alpha: int = 220,
    color: Optional[str] = None,
    detail: int = 2,
) -> None:
    """Crisp built-in 6-fold crystalline snowflake fallback renderer."""
    base = _safe_qcolor(color, "#e8f8ff")
    a = int(_clamp(alpha, 0, 255))
    if a <= 0 or radius <= 0.4:
        return

    painter.save()
    try:
        painter.translate(x, y)
        painter.rotate(rotation_deg)

        # Soft outer halo
        halo = QRadialGradient(0.0, 0.0, radius * 1.45)
        halo.setColorAt(0.0, QColor(base.red(), base.green(), base.blue(), int(a * 0.42)))
        halo.setColorAt(0.55, QColor(base.red(), base.green(), base.blue(), int(a * 0.14)))
        halo.setColorAt(1.0, QColor(base.red(), base.green(), base.blue(), 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(halo))
        painter.drawEllipse(QPointF(0.0, 0.0), radius * 1.45, radius * 1.45)

        # 6 crystalline arms
        arm_col = QColor(base.red(), base.green(), base.blue(), a)
        pen = QPen(arm_col, max(0.85, radius * 0.12))
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        painter.setPen(pen)

        sub_pen = QPen(
            QColor(base.red(), base.green(), base.blue(), int(a * 0.85)),
            max(0.65, radius * 0.085),
        )
        sub_pen.setCapStyle(Qt.PenCapStyle.RoundCap)

        for i in range(6):
            painter.save()
            painter.rotate(i * 60.0)
            painter.setPen(pen)
            painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))

            if detail >= 1 and radius >= 3.0:
                painter.setPen(sub_pen)
                b1_y = -radius * 0.52
                b1_len = radius * 0.34
                painter.drawLine(QPointF(0.0, b1_y), QPointF(-b1_len * 0.72, b1_y - b1_len * 0.68))
                painter.drawLine(QPointF(0.0, b1_y), QPointF(b1_len * 0.72, b1_y - b1_len * 0.68))

            if detail >= 2 and radius >= 5.0:
                b2_y = -radius * 0.78
                b2_len = radius * 0.22
                painter.drawLine(QPointF(0.0, b2_y), QPointF(-b2_len * 0.7, b2_y - b2_len * 0.65))
                painter.drawLine(QPointF(0.0, b2_y), QPointF(b2_len * 0.7, b2_y - b2_len * 0.65))
            painter.restore()

        # Center crystal gem
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, min(255, int(a * 1.1))))
        painter.drawEllipse(QPointF(0.0, 0.0), max(0.8, radius * 0.16), max(0.8, radius * 0.16))
    finally:
        painter.restore()


def _fallback_draw_fairy_bulb(
    painter: QPainter,
    x: float,
    y: float,
    radius: float,
    color_hex: str,
    intensity: float = 1.0,
) -> None:
    """Warm glowing teardrop fairy-light bulb fallback renderer."""
    if radius <= 0.5:
        return
    inten = _clamp(intensity, 0.0, 1.5)
    col = _safe_qcolor(color_hex, "#ffd166")
    painter.save()
    try:
        painter.translate(x, y)

        # Outer warm bloom
        glow_r = radius * (2.3 + 1.2 * min(inten, 1.3))
        grad = QRadialGradient(0.0, radius * 0.12, glow_r)
        grad.setColorAt(0.0, QColor(col.red(), col.green(), col.blue(), int(_clamp(155 * inten, 0, 255))))
        grad.setColorAt(0.38, QColor(col.red(), col.green(), col.blue(), int(_clamp(72 * inten, 0, 255))))
        grad.setColorAt(1.0, QColor(col.red(), col.green(), col.blue(), 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(grad))
        painter.drawEllipse(QPointF(0.0, radius * 0.12), glow_r, glow_r)

        # Teardrop glass bulb body matching christmas_assets.draw_fairy_bulb geometry
        neck_y = -radius * 0.88
        tip_y = radius * 1.26
        bulb_path = QPainterPath()
        bulb_path.moveTo(-radius * 0.42, neck_y)
        bulb_path.cubicTo(-radius * 1.12, -radius * 0.05, -radius * 0.92, radius * 0.90, 0.0, tip_y)
        bulb_path.cubicTo(radius * 0.92, radius * 0.90, radius * 1.12, -radius * 0.05, radius * 0.42, neck_y)
        bulb_path.closeSubpath()

        body_grad = QRadialGradient(-radius * 0.15, -radius * 0.1, radius * 1.4)
        body_grad.setColorAt(0.0, QColor(255, 255, 255, int(_clamp(200 + 55 * inten, 0, 255))))
        body_grad.setColorAt(0.45, QColor(col.red(), col.green(), col.blue(), 245))
        body_grad.setColorAt(1.0, col.darker(150))
        painter.setBrush(QBrush(body_grad))
        painter.drawPath(bulb_path)

        # Dark evergreen socket cap
        sock_w = radius * 1.0
        sock_h = max(1.6, radius * 0.6)
        painter.setBrush(QColor(22, 68, 42, 240))
        painter.drawRoundedRect(
            QRectF(-sock_w * 0.5, neck_y - sock_h * 0.78, sock_w, sock_h),
            sock_h * 0.25,
            sock_h * 0.25,
        )
    finally:
        painter.restore()


def _fallback_draw_holly_cluster(
    painter: QPainter,
    x: float,
    y: float,
    scale: float = 1.0,
    rotation_deg: float = 0.0,
    alpha: int = 255,
) -> None:
    """Miniature holly leaves & crimson berries fallback (matches christmas_assets orientation)."""
    a = int(_clamp(alpha, 0, 255))
    if a <= 0 or scale <= 0.0:
        return
    painter.save()
    try:
        painter.translate(x, y)
        painter.rotate(rotation_deg)
        painter.scale(scale, scale)

        # Three symmetric upward-fanned evergreen leaves matching christmas_assets.draw_holly_cluster
        leaf_pen = QPen(QColor(12, 62, 36, a), 1.0)
        leaf_brush = QBrush(QColor(24, 124, 68, a))
        painter.setPen(leaf_pen)
        painter.setBrush(leaf_brush)
        for angle, length, half_w in ((-92.0, 16.0, 6.2), (-152.0, 22.5, 8.6), (-28.0, 22.5, 8.6)):
            painter.save()
            painter.rotate(angle)
            path = QPainterPath()
            path.moveTo(0.0, 0.0)
            path.quadTo(length * 0.5, -half_w, length, 0.0)
            path.quadTo(length * 0.5, half_w, 0.0, 0.0)
            painter.drawPath(path)
            painter.restore()

        # Three bright ruby berries at stem hub
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(225, 36, 62, a))
        for bx, by, br in ((-3.2, 1.4, 3.5), (3.2, 1.4, 3.5), (0.0, -2.8, 3.8)):
            painter.drawEllipse(QPointF(bx, by), br, br)
        painter.setBrush(QColor(255, 232, 238, int(a * 0.85)))
        for bx, by in ((-4.1, 0.4), (2.3, 0.4), (-0.9, -3.9)):
            painter.drawEllipse(QPointF(bx, by), 1.05, 0.85)
    finally:
        painter.restore()


class _VortexImpulse:
    """Decaying snow-globe swirl force field."""

    __slots__ = ("cx", "cy", "strength", "age", "duration", "radius", "spin_dir")

    def __init__(
        self,
        cx: float,
        cy: float,
        strength: float = 1.0,
        duration: float = 1.55,
        radius: float = 340.0,
        spin_dir: float = 1.0,
    ) -> None:
        self.cx = cx
        self.cy = cy
        self.strength = strength
        self.age = 0.0
        self.duration = max(0.2, duration)
        self.radius = max(80.0, radius)
        self.spin_dir = 1.0 if spin_dir >= 0 else -1.0


class SnowParticle:
    """Lightweight slotted snow particle across 3 parallax depth layers.

    Layers:
    - ``0`` (Far): Tiny soft glowing atmospheric snowdots drifting gently.
    - ``1`` (Mid): Crisp medium snowflakes swaying smoothly in winter wind.
    - ``2`` (Near): Detailed rotating 6-fold crystalline snowflakes with sparkle.
    """

    __slots__ = (
        "x",
        "y",
        "vx",
        "vy",
        "base_vy",
        "radius",
        "layer",
        "alpha",
        "rotation",
        "rot_speed",
        "sway_amp",
        "sway_freq",
        "sway_phase",
        "twinkle_phase",
        "twinkle_speed",
        "variant",
        "tint",
        "depth",
    )

    def __init__(
        self,
        x: float = 0.0,
        y: float = 0.0,
        vx: float = 0.0,
        vy: float = 28.0,
        radius: float = 2.0,
        layer: int = 0,
        alpha: float = 180.0,
        rotation: float = 0.0,
        rot_speed: float = 0.0,
        sway_amp: float = 12.0,
        sway_freq: float = 1.2,
        sway_phase: float = 0.0,
        twinkle_phase: float = 0.0,
        twinkle_speed: float = 2.0,
        variant: int = 0,
        tint: str = "#e8f8ff",
        depth: float = 0.5,
    ) -> None:
        self.x = x
        self.y = y
        self.vx = vx
        self.vy = vy
        self.base_vy = vy
        self.radius = radius
        self.layer = layer
        self.alpha = alpha
        self.rotation = rotation
        self.rot_speed = rot_speed
        self.sway_amp = sway_amp
        self.sway_freq = sway_freq
        self.sway_phase = sway_phase
        self.twinkle_phase = twinkle_phase
        self.twinkle_speed = twinkle_speed
        self.variant = variant
        self.tint = tint
        self.depth = depth

    def __repr__(self) -> str:
        return (
            f"SnowParticle(layer={self.layer}, pos=({self.x:.1f}, {self.y:.1f}), "
            f"r={self.radius:.1f}, alpha={self.alpha:.0f})"
        )


class SnowSimulation:
    """Delta-time 3-layer parallax snow & crystalline snowflake simulation.

    Features smooth sinusoidal wind gusts, per-flake harmonic flutter,
    snow-globe swirl vortexes, cached snowflake pixmap blitting, and an
    optional frosted bottom snowdrift ridge.
    """

    def __init__(
        self,
        width: float = 980.0,
        height: float = 700.0,
        count: int = 115,
        intensity: float = 1.0,
        seed: Optional[int] = None,
    ) -> None:
        self._rng = random.Random(seed)
        self._width: float = max(1.0, float(width))
        self._height: float = max(1.0, float(height))
        self._base_count: int = max(12, int(count))
        self._intensity: float = _clamp(float(intensity), 0.0, 2.0)

        self._time: float = 0.0
        self._wind: float = 0.0
        self._speaking_energy: float = 0.0
        self._speak_vortex_cooldown: float = 0.0
        self._vortex_flip: float = 1.0

        self.particles: list[SnowParticle] = []
        self._vortexes: list[_VortexImpulse] = []

        # Pixmap & snowdrift geometry caches (lazily populated during render)
        self._dot_cache: dict[str, QPixmap] = {}
        self._flake_cache: dict[tuple[int, int, str], Optional[QPixmap]] = {}
        self._drift_cache_key: tuple[int, int] = (-1, -1)
        self._drift_back_path: QPainterPath = QPainterPath()
        self._drift_front_path: QPainterPath = QPainterPath()
        self._drift_rim_path: QPainterPath = QPainterPath()
        self._drift_crest_pts: list[tuple[float, float]] = []
        self._drift_max_h: float = 14.0

        self._populate(self._target_count())

    # ------------------------------------------------------------------
    # Configuration & lifecycle
    # ------------------------------------------------------------------

    def _target_count(self) -> int:
        if self._intensity <= 0.001:
            return 0
        return max(10, int(round(self._base_count * self._intensity)))

    @property
    def intensity(self) -> float:
        return self._intensity

    def set_intensity(self, intensity: float) -> None:
        """Adjust snow density smoothly (0.0 = off, 1.0 = default, up to 2.0)."""
        self._intensity = _clamp(float(intensity), 0.0, 2.0)
        target = self._target_count()
        cur = len(self.particles)
        if target > cur:
            for _ in range(target - cur):
                layer = self._pick_layer()
                self.particles.append(
                    self._spawn_particle(layer, self._width, self._height, random_y=True)
                )
            self.particles.sort(key=lambda p: p.layer)
        elif target < cur:
            # Trim proportionally across layers while preserving exact target count
            keep_ratio = target / max(1, cur)
            by_layer: dict[int, list[SnowParticle]] = {0: [], 1: [], 2: []}
            for p in self.particles:
                by_layer.setdefault(p.layer, []).append(p)
            counts: dict[int, int] = {}
            for lyr in (0, 1, 2):
                counts[lyr] = min(len(by_layer[lyr]), int(round(len(by_layer[lyr]) * keep_ratio)))
            # Reconcile any +/-1 rounding drift cleanly on the largest layer
            diff = target - sum(counts.values())
            for lyr in (0, 1, 2):
                if diff == 0:
                    break
                if diff > 0 and counts[lyr] < len(by_layer[lyr]):
                    add = min(diff, len(by_layer[lyr]) - counts[lyr])
                    counts[lyr] += add
                    diff -= add
                elif diff < 0 and counts[lyr] > 0:
                    rem = min(-diff, counts[lyr])
                    counts[lyr] -= rem
                    diff += rem
            trimmed: list[SnowParticle] = []
            for lyr in (0, 1, 2):
                trimmed.extend(by_layer[lyr][: counts[lyr]])
            self.particles = trimmed

    def reset(self, width: Optional[float] = None, height: Optional[float] = None) -> None:
        """Re-seed all particles across the viewport."""
        if width is not None:
            self._width = max(1.0, float(width))
        if height is not None:
            self._height = max(1.0, float(height))
        self._vortexes.clear()
        self._populate(self._target_count())

    def _pick_layer(self) -> int:
        r = self._rng.random()
        if r < 0.48:
            return 0  # Far atmospheric bokeh dots
        if r < 0.82:
            return 1  # Mid swaying snowflakes
        return 2  # Near detailed rotating crystals

    def _populate(self, count: int) -> None:
        self.particles.clear()
        for i in range(count):
            # Deterministic layer ratio: ~48% far, ~34% mid, ~18% near
            frac = i / max(1, count)
            if frac < 0.48:
                layer = 0
            elif frac < 0.82:
                layer = 1
            else:
                layer = 2
            self.particles.append(
                self._spawn_particle(layer, self._width, self._height, random_y=True)
            )
        self.particles.sort(key=lambda p: p.layer)

    def _spawn_particle(
        self,
        layer: int,
        width: float,
        height: float,
        *,
        random_y: bool = False,
    ) -> SnowParticle:
        rng = self._rng
        margin = 24.0
        x = rng.uniform(-margin, width + margin)

        if layer == 0:
            radius = rng.uniform(1.1, 2.3)
            vy = rng.uniform(14.0, 28.0)
            alpha = rng.uniform(80.0, 155.0)
            rot_speed = 0.0
            sway_amp = rng.uniform(6.0, 15.0)
            sway_freq = rng.uniform(0.45, 0.95)
            depth = rng.uniform(0.28, 0.48)
            twinkle_speed = rng.uniform(1.0, 2.2)
            variant = 0
        elif layer == 1:
            radius = rng.uniform(2.7, 5.0)
            vy = rng.uniform(28.0, 50.0)
            alpha = rng.uniform(135.0, 205.0)
            rot_speed = rng.uniform(-34.0, 34.0)
            sway_amp = rng.uniform(14.0, 28.0)
            sway_freq = rng.uniform(0.75, 1.45)
            depth = rng.uniform(0.58, 0.84)
            twinkle_speed = rng.uniform(1.6, 3.0)
            # Curated crisp mid-layer crystal silhouettes (fits comfortably in asset LRU cache)
            variant = rng.choice((0, 2, 3, 5))
        else:
            radius = rng.uniform(5.8, 11.4)
            vy = rng.uniform(44.0, 74.0)
            alpha = rng.uniform(170.0, 240.0)
            rot_speed = rng.uniform(-46.0, 46.0)
            if abs(rot_speed) < 12.0:
                rot_speed = 16.0 if rot_speed >= 0 else -16.0
            sway_amp = rng.uniform(20.0, 38.0)
            sway_freq = rng.uniform(0.85, 1.65)
            depth = rng.uniform(0.95, 1.32)
            twinkle_speed = rng.uniform(2.1, 4.0)
            # Use all 6 ornate snowflake geometries from christmas_assets
            variant = rng.randint(0, 5)

        if random_y:
            y = rng.uniform(-margin, height + margin)
        else:
            y = rng.uniform(-radius * 3.0 - 16.0, -radius - 2.0)

        return SnowParticle(
            x=x,
            y=y,
            vx=0.0,
            vy=vy,
            radius=radius,
            layer=layer,
            alpha=alpha,
            rotation=rng.uniform(0.0, 360.0),
            rot_speed=rot_speed,
            sway_amp=sway_amp,
            sway_freq=sway_freq,
            sway_phase=rng.uniform(0.0, math.tau),
            twinkle_phase=rng.uniform(0.0, math.tau),
            twinkle_speed=twinkle_speed,
            variant=variant,
            tint=rng.choice(_SNOW_TINTS),
            depth=depth,
        )

    # ------------------------------------------------------------------
    # Physics & Snow-globe vortexes
    # ------------------------------------------------------------------

    def trigger_vortex(self, cx: float, cy: float, strength: float = 1.0) -> None:
        """Create a gentle snow-globe swirl impulse centered at ``(cx, cy)``."""
        cx_f = float(cx)
        cy_f = float(cy)
        if not (math.isfinite(cx_f) and math.isfinite(cy_f)):
            return
        s = _clamp(float(strength), 0.1, 3.0)
        self._vortex_flip *= -1.0
        spin = self._vortex_flip
        radius = max(240.0, min(self._width, self._height) * 0.56)

        self._vortexes.append(
            _VortexImpulse(
                cx=cx_f,
                cy=cy_f,
                strength=s,
                duration=1.55,
                radius=radius,
                spin_dir=spin,
            )
        )
        # Cap concurrent vortex fields so rapid triggers remain graceful
        if len(self._vortexes) > 4:
            self._vortexes = self._vortexes[-4:]

        # Immediate gentle swirl velocity impulse so the reaction feels instant
        inv_r = 1.0 / radius
        for p in self.particles:
            dx = p.x - cx_f
            dy = p.y - cy_f
            dist = math.hypot(dx, dy)
            if dist < 1.0 or dist > radius:
                continue
            falloff = (1.0 - dist * inv_r) ** 1.5
            nx = dx / dist
            ny = dy / dist
            # Tangential swirl + subtle outward/upward lift
            tx = -ny * spin
            ty = nx * spin
            imp = 58.0 * s * falloff * (0.45 + 0.55 * p.depth)
            p.vx += (tx * imp) + (nx * imp * 0.22)
            p.vy += (ty * imp * 0.72) - (16.0 * s * falloff * p.depth)

    def step(
        self,
        dt: float,
        width: float,
        height: float,
        speaking: bool = False,
    ) -> None:
        """Advance snow physics by ``dt`` seconds (clamped to ``<= 0.05``)."""
        dt = _clamp(float(dt), 0.0, 0.05)
        w_in = float(width)
        h_in = float(height)
        w = max(1.0, w_in) if math.isfinite(w_in) else self._width
        h = max(1.0, h_in) if math.isfinite(h_in) else self._height

        # Smoothly adapt particle distribution & active vortexes when viewport resizes
        if abs(w - self._width) > 2.0 or abs(h - self._height) > 2.0:
            if self._width <= 4.0 or self._height <= 4.0:
                if w > 4.0 and h > 4.0:
                    margin = 24.0
                    for p in self.particles:
                        p.x = self._rng.uniform(-margin, w + margin)
                        p.y = self._rng.uniform(-margin, h + margin)
                    for v in self._vortexes:
                        v.cx = w * 0.5
                        v.cy = h * 0.48
                        v.radius = max(240.0, min(w, h) * 0.56)
            else:
                sx = w / self._width
                sy = h / self._height
                for p in self.particles:
                    p.x *= sx
                    p.y *= sy
                for v in self._vortexes:
                    v.cx *= sx
                    v.cy *= sy
                    v.radius = max(240.0, min(w, h) * 0.56)
            self._width = w
            self._height = h

        if dt <= 0.0:
            return

        self._time += dt
        t = self._time

        # Smooth speaking energy ramp (0..1)
        target_energy = 1.0 if speaking else 0.0
        self._speaking_energy += (target_energy - self._speaking_energy) * min(1.0, dt * 4.5)

        # Gentle periodic snow-globe shimmer swirl while Jarvis is actively speaking
        if speaking:
            self._speak_vortex_cooldown -= dt
            if self._speak_vortex_cooldown <= 0.0:
                self.trigger_vortex(w * 0.46, h * 0.44, strength=0.42)
                self._speak_vortex_cooldown = 2.6
        else:
            self._speak_vortex_cooldown = 0.0

        # Global winter wind: layered low-frequency sinusoidal gusts
        base_breeze = (
            14.0 * math.sin(t * 0.27)
            + 9.5 * math.sin(t * 0.63 + 1.4)
            + 5.0 * math.cos(t * 1.18 + 0.5)
        )
        gust_gate = max(0.0, math.sin(t * 0.19 - 0.8)) ** 2
        gust = 24.0 * gust_gate * math.sin(t * 0.85 + 0.3)
        target_wind = (base_breeze + gust) * (1.0 + 0.28 * self._speaking_energy)
        self._wind += (target_wind - self._wind) * min(1.0, dt * 2.2)

        # Advance active vortex fields
        active_vortexes: list[_VortexImpulse] = []
        for v in self._vortexes:
            v.age += dt
            if v.age < v.duration:
                active_vortexes.append(v)
        self._vortexes = active_vortexes

        # Per-particle integration
        wind = self._wind
        drag = math.exp(-dt * 2.6)
        vy_relax = min(1.0, dt * 2.4)
        speak_boost = 1.0 + 0.16 * self._speaking_energy
        sin = math.sin
        hypot = math.hypot

        for p in self.particles:
            # Horizontal sinusoidal flutter + wind parallax
            flutter = p.sway_amp * sin(t * p.sway_freq + p.sway_phase)
            wind_dx = (wind * p.depth + flutter) * speak_boost

            # Apply active snow-globe vortexes
            if active_vortexes:
                for v in active_vortexes:
                    dx = p.x - v.cx
                    dy = p.y - v.cy
                    dist = hypot(dx, dy)
                    if 1.0 < dist < v.radius:
                        life = 1.0 - (v.age / v.duration)
                        falloff = (1.0 - dist / v.radius) * life
                        nx = dx / dist
                        ny = dy / dist
                        tx = -ny * v.spin_dir
                        ty = nx * v.spin_dir
                        accel = 130.0 * v.strength * falloff * (0.4 + 0.6 * p.depth)
                        p.vx += (tx * accel + nx * accel * 0.15) * dt
                        p.vy += (ty * accel * 0.65 - 24.0 * v.strength * falloff) * dt

            # Relax impulse velocities smoothly back toward terminal fall velocity
            p.vx *= drag
            target_vy = p.base_vy * speak_boost
            p.vy += (target_vy - p.vy) * vy_relax

            # Position & rotation update
            p.x += (wind_dx + p.vx) * dt
            p.y += p.vy * dt
            if p.rot_speed:
                p.rotation = (p.rotation + (p.rot_speed + p.vx * 0.25) * dt) % 360.0

            # Wrap around smoothly with off-screen margin
            margin = p.radius * 2.4 + 14.0
            if p.y > h + margin:
                p.y = -margin * self._rng.uniform(0.6, 1.35)
                p.x = self._rng.uniform(-margin, w + margin)
                p.vx *= 0.25
                p.vy = p.base_vy
            elif p.y < -margin * 1.8:
                # Gently cushion upward vortex lift instead of teleporting to bottom
                p.y = -margin * 1.8
                if p.vy < 0.0:
                    p.vy *= 0.35

            if p.x > w + margin:
                p.x = -margin
            elif p.x < -margin:
                p.x = w + margin

    # ------------------------------------------------------------------
    # Cached pixmap helpers
    # ------------------------------------------------------------------

    def _get_glow_dot_pixmap(self, tint: str) -> QPixmap:
        pix = self._dot_cache.get(tint)
        if pix is not None:
            return pix

        size = 32
        pix = QPixmap(size, size)
        pix.fill(Qt.GlobalColor.transparent)
        p = QPainter(pix)
        try:
            if p.isActive():
                p.setRenderHint(QPainter.RenderHint.Antialiasing, True)

                col = _safe_qcolor(tint, "#e8f8ff")
                center = size * 0.5
                grad = QRadialGradient(center, center, center)
                grad.setColorAt(0.0, QColor(255, 255, 255, 255))
                grad.setColorAt(0.26, QColor(col.red(), col.green(), col.blue(), 225))
                grad.setColorAt(0.58, QColor(col.red(), col.green(), col.blue(), 76))
                grad.setColorAt(1.0, QColor(col.red(), col.green(), col.blue(), 0))
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(QBrush(grad))
                p.drawEllipse(QPointF(center, center), center, center)
        finally:
            p.end()

        self._dot_cache[tint] = pix
        return pix

    def _get_crystal_pixmap(self, size_bucket: int, variant: int, tint: str) -> Optional[QPixmap]:
        key = (size_bucket, variant, tint)
        if key in self._flake_cache:
            return self._flake_cache[key]

        assets = _get_christmas_assets()
        pix: Optional[QPixmap] = None
        if assets is not None and hasattr(assets, "get_snowflake_pixmap"):
            try:
                candidate = assets.get_snowflake_pixmap(size_bucket, variant=variant, tint=tint)
                if isinstance(candidate, QPixmap) and not candidate.isNull():
                    pix = candidate
            except Exception:
                pix = None

        self._flake_cache[key] = pix
        return pix

    # ------------------------------------------------------------------
    # Rendering
    # ------------------------------------------------------------------

    def render(
        self,
        painter: QPainter,
        width: float,
        height: float,
        include_drift: bool = True,
        opacity: float = 1.0,
    ) -> None:
        """Render all 3 parallax snow layers and optional bottom snowdrift."""
        w_f = float(width)
        h_f = float(height)
        if not (math.isfinite(w_f) and math.isfinite(h_f)):
            return
        op = _clamp(float(opacity) * _clamp(float(painter.opacity()), 0.0, 1.0), 0.0, 1.0)
        if op <= 0.002 or w_f <= 1.0 or h_f <= 1.0:
            return

        painter.save()
        try:
            painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
            painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)

            t = self._time
            sin = math.sin
            assets = _get_christmas_assets()
            assets_draw_flake = getattr(assets, "draw_snowflake", None) if assets is not None else None

            # Draw subtle bottom snowdrift first so near snowflakes fall gracefully across it
            if include_drift:
                self._render_snowdrift(painter, width, height, op)

            # Render sorted parallax particles (Layer 0 -> Layer 1 -> Layer 2)
            for p in self.particles:
                twinkle = 0.5 + 0.5 * sin(t * p.twinkle_speed + p.twinkle_phase)
                eff_alpha = _clamp((p.alpha / 255.0) * (0.78 + 0.22 * twinkle) * op, 0.0, 1.0)
                if eff_alpha <= 0.01:
                    continue

                if p.layer == 0:
                    # Far layer: soft luminous atmospheric snowdot
                    dot = self._get_glow_dot_pixmap(p.tint)
                    draw_r = p.radius * 2.1
                    painter.setOpacity(eff_alpha)
                    painter.drawPixmap(
                        QRectF(p.x - draw_r, p.y - draw_r, draw_r * 2.0, draw_r * 2.0),
                        dot,
                        QRectF(dot.rect()),
                    )

                elif p.layer == 1:
                    # Mid layer: crisp swaying snowflake with subtle luminous aura
                    pix = self._get_crystal_pixmap(24, p.variant, p.tint)
                    if pix is not None:
                        draw_d = p.radius * 2.55
                        half = draw_d * 0.5
                        painter.save()
                        painter.setOpacity(eff_alpha)
                        painter.translate(p.x, p.y)
                        painter.rotate(p.rotation)
                        painter.drawPixmap(
                            QRectF(-half, -half, draw_d, draw_d),
                            pix,
                            QRectF(pix.rect()),
                        )
                        painter.restore()
                    else:
                        # Fallback to glowing dot + micro-crystal
                        alpha_255 = int(eff_alpha * 255.0)
                        painter.setOpacity(1.0)
                        if assets_draw_flake is not None:
                            try:
                                assets_draw_flake(
                                    painter,
                                    p.x,
                                    p.y,
                                    p.radius,
                                    p.rotation,
                                    alpha=alpha_255,
                                    color=p.tint,
                                    detail=1,
                                    variant=p.variant,
                                )
                            except Exception:
                                _fallback_draw_snowflake(
                                    painter, p.x, p.y, p.radius, p.rotation, alpha_255, p.tint, detail=1
                                )
                        else:
                            _fallback_draw_snowflake(
                                painter, p.x, p.y, p.radius, p.rotation, alpha_255, p.tint, detail=1
                            )

                else:
                    # Near layer: ornate detail=3 rotating 6-fold crystalline snowflake + sparkle
                    # Using a single 48px bucket hits detail=3 in christmas_assets while keeping
                    # total unique (size, variant, tint) entries <= 50 (inside asset LRU cache).
                    pix = self._get_crystal_pixmap(48, p.variant, p.tint)
                    if pix is not None:
                        draw_d = p.radius * 2.55
                        half = draw_d * 0.5
                        painter.save()
                        painter.setOpacity(eff_alpha)
                        painter.translate(p.x, p.y)
                        painter.rotate(p.rotation)
                        painter.drawPixmap(
                            QRectF(-half, -half, draw_d, draw_d),
                            pix,
                            QRectF(pix.rect()),
                        )
                        painter.restore()
                    else:
                        alpha_255 = int(eff_alpha * 255.0)
                        painter.setOpacity(1.0)
                        if assets_draw_flake is not None:
                            try:
                                assets_draw_flake(
                                    painter,
                                    p.x,
                                    p.y,
                                    p.radius,
                                    p.rotation,
                                    alpha=alpha_255,
                                    color=p.tint,
                                    detail=2,
                                    variant=p.variant,
                                )
                            except Exception:
                                _fallback_draw_snowflake(
                                    painter, p.x, p.y, p.radius, p.rotation, alpha_255, p.tint, detail=2
                                )
                        else:
                            _fallback_draw_snowflake(
                                painter, p.x, p.y, p.radius, p.rotation, alpha_255, p.tint, detail=2
                            )

                    # Subtle diamond sparkle glint on twinkle crest
                    if twinkle > 0.80:
                        glint = ((twinkle - 0.80) / 0.20) * eff_alpha
                        self._render_sparkle_glint(painter, p.x, p.y, p.radius * 0.82, glint)
        finally:
            painter.restore()

    def _render_sparkle_glint(
        self,
        painter: QPainter,
        x: float,
        y: float,
        size: float,
        intensity: float,
    ) -> None:
        a = int(_clamp(intensity * 225.0, 0.0, 240.0))
        if a <= 8 or size <= 1.0:
            return
        painter.save()
        painter.setOpacity(1.0)
        painter.translate(x, y)

        # Tapered 4-point diamond starlight cross
        arm = size
        waist = max(0.55, size * 0.16)
        star = QPainterPath()
        star.moveTo(0.0, -arm)
        star.lineTo(waist, -waist)
        star.lineTo(arm, 0.0)
        star.lineTo(waist, waist)
        star.lineTo(0.0, arm)
        star.lineTo(-waist, waist)
        star.lineTo(-arm, 0.0)
        star.lineTo(-waist, -waist)
        star.closeSubpath()

        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 253, 242, a))
        painter.drawPath(star)

        # Delicate diagonal micro-rays
        diag = size * 0.42
        diag_pen = QPen(QColor(232, 248, 255, int(a * 0.55)), 0.75)
        diag_pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        painter.setPen(diag_pen)
        painter.drawLine(QPointF(-diag, -diag), QPointF(diag, diag))
        painter.drawLine(QPointF(diag, -diag), QPointF(-diag, diag))

        # Bright crystalline pinhole core
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, min(255, int(a * 1.1))))
        painter.drawEllipse(QPointF(0.0, 0.0), max(1.1, size * 0.18), max(1.1, size * 0.18))
        painter.restore()

    @staticmethod
    def _build_smooth_ridge_paths(
        pts: list[QPointF],
        width: float,
        height: float,
    ) -> tuple[QPainterPath, QPainterPath]:
        """Convert sampled crest points into quadratic-Bezier smoothed fill & rim paths."""
        fill_path = QPainterPath()
        rim_path = QPainterPath()
        if not pts:
            return fill_path, rim_path

        fill_path.moveTo(0.0, height)
        fill_path.lineTo(pts[0])
        rim_path.moveTo(pts[0])

        for i in range(1, len(pts)):
            prev = pts[i - 1]
            curr = pts[i]
            mid = QPointF((prev.x() + curr.x()) * 0.5, (prev.y() + curr.y()) * 0.5)
            fill_path.quadTo(prev, mid)
            rim_path.quadTo(prev, mid)

        fill_path.lineTo(pts[-1])
        rim_path.lineTo(pts[-1])
        fill_path.lineTo(width, height)
        fill_path.closeSubpath()
        return fill_path, rim_path

    def _ensure_snowdrift_geometry(self, width: float, height: float) -> None:
        key = (int(round(width)), int(round(height)))
        if key == self._drift_cache_key:
            return
        self._drift_cache_key = key

        max_h = min(height * 0.45, min(19.0, max(10.0, height * 0.026)))
        self._drift_max_h = max_h
        steps = max(24, min(64, int(width // 28)))
        dx = width / steps
        inv_w = 1.0 / max(1.0, width)

        back_pts: list[QPointF] = []
        front_pts: list[QPointF] = []
        crest_pts: list[tuple[float, float]] = []

        for i in range(steps + 1):
            x = i * dx
            nx = x * inv_w
            back_ridge = (
                max_h * 0.68
                + max_h * 0.24 * math.sin(nx * math.tau * 1.5 + 0.9)
                + max_h * 0.12 * math.cos(nx * math.tau * 3.1 + 2.0)
            )
            back_pts.append(QPointF(x, height - back_ridge))

            front_ridge = (
                max_h * 0.44
                + max_h * 0.22 * math.sin(nx * math.tau * 2.0 - 0.4)
                + max_h * 0.11 * math.sin(nx * math.tau * 4.5 + 1.2)
            )
            fy = height - front_ridge
            front_pts.append(QPointF(x, fy))
            if i % 4 == 2:
                crest_pts.append((x, fy))

        self._drift_back_path, _ = self._build_smooth_ridge_paths(back_pts, width, height)
        self._drift_front_path, self._drift_rim_path = self._build_smooth_ridge_paths(
            front_pts, width, height
        )
        self._drift_crest_pts = crest_pts

    def _render_snowdrift(
        self,
        painter: QPainter,
        width: float,
        height: float,
        opacity: float,
    ) -> None:
        """Render a delicate frosted bottom snowdrift ridge without blocking UI."""
        self._ensure_snowdrift_geometry(width, height)
        max_h = self._drift_max_h

        painter.save()
        painter.setOpacity(opacity)

        # Back translucent frost dune
        back_grad = QLinearGradient(0.0, height - max_h * 1.15, 0.0, height)
        back_grad.setColorAt(0.0, QColor(178, 224, 255, 44))
        back_grad.setColorAt(1.0, QColor(130, 195, 240, 16))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(back_grad))
        painter.drawPath(self._drift_back_path)

        # Foreground sculpted snowdrift + crisp top frost rim
        front_grad = QLinearGradient(0.0, height - max_h, 0.0, height)
        front_grad.setColorAt(0.0, QColor(242, 251, 255, 80))
        front_grad.setColorAt(0.55, QColor(198, 232, 255, 50))
        front_grad.setColorAt(1.0, QColor(168, 214, 248, 28))
        painter.setBrush(QBrush(front_grad))
        painter.drawPath(self._drift_front_path)

        rim_pen = QPen(QColor(248, 253, 255, 98), 1.15)
        painter.setPen(rim_pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.drawPath(self._drift_rim_path)

        # Tiny shimmering frost sparkles along the drift ridge
        t = self._time
        painter.setPen(Qt.PenStyle.NoPen)
        for idx, (cx, cy) in enumerate(self._drift_crest_pts):
            shimmer = 0.5 + 0.5 * math.sin(t * 2.4 + idx * 1.73)
            if shimmer > 0.72:
                sa = int(((shimmer - 0.72) / 0.28) * 155)
                painter.setBrush(QColor(255, 255, 255, sa))
                painter.drawEllipse(QPointF(cx, cy + 1.1), 1.25, 1.25)

        painter.restore()


class SnowOverlay(QWidget):
    """Full-window click-through transparent PyQt6 snow overlay at 60fps.

    Uses ``WA_TransparentForMouseEvents``, ``WA_TranslucentBackground``, and
    ``WA_NoSystemBackground`` so all mouse/keyboard interactions pass straight
    through to underlying widgets.
    """

    def __init__(
        self,
        parent: Optional[QWidget] = None,
        *,
        intensity: float = 1.0,
        include_drift: bool = True,
        count: int = 115,
    ) -> None:
        super().__init__(parent)
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.setStyleSheet("background: transparent;")

        init_w = float(parent.width()) if parent is not None and parent.width() > 0 else 980.0
        init_h = float(parent.height()) if parent is not None and parent.height() > 0 else 700.0
        if parent is not None:
            self.setGeometry(parent.rect())
            parent.installEventFilter(self)

        self._sim = SnowSimulation(width=init_w, height=init_h, count=count, intensity=intensity)
        self._include_drift: bool = bool(include_drift)
        self._enabled: bool = True
        self._speaking: bool = False
        self._opacity: float = 1.0
        self._target_opacity: float = 1.0
        self._last_t: Optional[float] = None

        self._timer = QTimer(self)
        self._timer.setTimerType(Qt.TimerType.PreciseTimer)
        self._timer.setInterval(16)
        self._timer.timeout.connect(self._on_tick)
        if parent is not None and parent.isVisible():
            self.show()
            self.raise_()
        if self.isVisible() and self._enabled and not self._timer.isActive():
            self._last_t = time.perf_counter()
            self._timer.start()

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    @property
    def simulation(self) -> SnowSimulation:
        """Access the underlying ``SnowSimulation`` instance."""
        return self._sim

    def is_enabled(self) -> bool:
        return self._enabled

    def set_enabled(self, enabled: bool) -> None:
        """Smoothly fade snow overlay in or out; pauses timer when fully hidden."""
        enabled = bool(enabled)
        self._enabled = enabled
        self._target_opacity = 1.0 if enabled else 0.0
        if enabled:
            if self.parentWidget() is not None:
                self.setGeometry(self.parentWidget().rect())
            self.show()
            self.raise_()
            if self.isVisible() and not self._timer.isActive():
                self._last_t = time.perf_counter()
                self._timer.start()
        elif self._opacity <= 0.005 or not self.isVisible() or not self._timer.isActive():
            self._opacity = 0.0
            self._timer.stop()
            self._last_t = None
            self.hide()

    def set_speaking(self, speaking: bool) -> None:
        """Notify overlay when JARVIS is speaking to stir a gentle snow-globe swirl."""
        speaking = bool(speaking)
        if speaking and not self._speaking and self._enabled:
            w = max(1.0, float(self.width()))
            h = max(1.0, float(self.height()))
            self._sim.trigger_vortex(w * 0.48, h * 0.44, strength=0.85)
        self._speaking = speaking

    def set_intensity(self, intensity: float) -> None:
        """Set snowfall density multiplier (0.0 .. 2.0)."""
        self._sim.set_intensity(intensity)

    def set_include_drift(self, include_drift: bool) -> None:
        """Toggle the subtle frosted bottom snowdrift ridge."""
        self._include_drift = bool(include_drift)
        self.update()

    def trigger_vortex(
        self,
        cx: Optional[float] = None,
        cy: Optional[float] = None,
        strength: float = 1.0,
    ) -> None:
        """Trigger a snow-globe swirl impulse at ``(cx, cy)`` (defaults to center)."""
        w = float(self.width()) if self.width() > 1 else self._sim._width
        h = float(self.height()) if self.height() > 1 else self._sim._height
        vx = w * 0.5 if cx is None else float(cx)
        vy = h * 0.48 if cy is None else float(cy)
        self._sim.trigger_vortex(vx, vy, strength=strength)

    def stop(self) -> None:
        """Stop the 60fps animation timer cleanly (safe to call on window close)."""
        self._timer.stop()
        self._last_t = None

    # ------------------------------------------------------------------
    # Qt event integration
    # ------------------------------------------------------------------

    def eventFilter(self, watched: Optional[QObject], event: Optional[QEvent]) -> bool:
        if watched is not None and watched is self.parentWidget() and event is not None:
            etype = event.type()
            if etype == QEvent.Type.Resize:
                self.setGeometry(self.parentWidget().rect())
                if self._enabled and self.isVisible():
                    self.raise_()
            elif etype == QEvent.Type.Show and self._enabled:
                self.setGeometry(self.parentWidget().rect())
                self.raise_()
        return super().eventFilter(watched, event)

    def showEvent(self, event: Any) -> None:
        super().showEvent(event)
        if self._enabled:
            self.raise_()
            if not self._timer.isActive():
                self._last_t = time.perf_counter()
                self._timer.start()
        elif self._opacity <= 0.005:
            self._opacity = 0.0
            self.hide()

    def hideEvent(self, event: Any) -> None:
        super().hideEvent(event)
        if self._timer.isActive():
            self._timer.stop()
            self._last_t = None

    def closeEvent(self, event: Any) -> None:
        self.stop()
        super().closeEvent(event)

    def _on_tick(self) -> None:
        now = time.perf_counter()
        if self._last_t is None:
            dt = 0.016
        else:
            dt = _clamp(now - self._last_t, 0.0, 0.05)
        self._last_t = now

        # Smooth opacity fade for enable/disable transitions
        if abs(self._target_opacity - self._opacity) > 0.002:
            self._opacity += (self._target_opacity - self._opacity) * min(1.0, dt * 6.5)
        else:
            self._opacity = self._target_opacity

        if not self._enabled and self._opacity <= 0.005:
            self._opacity = 0.0
            self._timer.stop()
            self._last_t = None
            self.hide()
            return

        w = self.width()
        h = self.height()
        if w > 1 and h > 1 and self.isVisible():
            self._sim.step(dt, float(w), float(h), speaking=self._speaking)
            self.update()

    def paintEvent(self, event: Any) -> None:
        if self._opacity <= 0.004 or self.width() <= 1 or self.height() <= 1:
            return
        painter = QPainter(self)
        if not painter.isActive():
            return
        try:
            self._sim.render(
                painter,
                float(self.width()),
                float(self.height()),
                include_drift=self._include_drift,
                opacity=self._opacity,
            )
        finally:
            painter.end()


class _GarlandBulb:
    """Precomputed fairy bulb slot along the garland drape."""

    __slots__ = ("x", "y", "cord_y", "color", "phase", "speed", "radius")

    def __init__(
        self,
        x: float,
        y: float,
        cord_y: float,
        color: str,
        phase: float,
        speed: float,
        radius: float,
    ) -> None:
        self.x = x
        self.y = y
        self.cord_y = cord_y
        self.color = color
        self.phase = phase
        self.speed = speed
        self.radius = radius


class ChristmasGarlandBar(QWidget):
    """Fixed 18px decorative holiday banner with draped pine garland & fairy lights.

    Features:
    - Graceful scalloped evergreen pine-garland cord with frosted highlights
    - Miniature holly clusters at swag pinch points (via ``christmas_assets``)
    - Smoothly twinkling multi-color fairy bulbs (``#ffd166``, ``#ff4d5e``,
      ``#2ee68a``, ``#7dd3fc``, ``#ff9f43``) via ``christmas_assets.draw_fairy_bulb``
    """

    GARLAND_HEIGHT: int = 18

    def __init__(self, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self.setFixedHeight(self.GARLAND_HEIGHT)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)

        self._enabled: bool = True
        self._time: float = 0.0
        self._last_t: Optional[float] = None
        self._cached_width: int = -1
        self._cached_dpr: float = 0.0
        self._static_pixmap: Optional[QPixmap] = None

        # Cached geometry rebuilt only when width changes
        self._cord_path: QPainterPath = QPainterPath()
        self._needles: list[tuple[float, float, float, float, int]] = []
        self._holly_points: list[tuple[float, float, float]] = []
        self._bulbs: list[_GarlandBulb] = []

        self._timer = QTimer(self)
        self._timer.setTimerType(Qt.TimerType.PreciseTimer)
        self._timer.setInterval(16)
        self._timer.timeout.connect(self._on_tick)
        if parent is not None and parent.isVisible():
            self.show()
            self.raise_()
        if self.isVisible() and self._enabled and not self._timer.isActive():
            self._last_t = time.perf_counter()
            self._timer.start()

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def is_enabled(self) -> bool:
        return self._enabled

    def set_enabled(self, enabled: bool) -> None:
        """Show/hide the garland bar and start/stop its twinkle timer cleanly."""
        enabled = bool(enabled)
        self._enabled = enabled
        self.setVisible(enabled)
        if enabled:
            if self.isVisible() and not self._timer.isActive():
                self._last_t = time.perf_counter()
                self._timer.start()
            self.update()
        else:
            self._timer.stop()
            self._last_t = None

    def stop(self) -> None:
        """Stop the garland animation timer cleanly."""
        self._timer.stop()
        self._last_t = None

    # ------------------------------------------------------------------
    # Geometry & static-layer pixmap caching
    # ------------------------------------------------------------------

    def _rebuild_geometry(self, width: int) -> None:
        self._cached_width = width
        self._static_pixmap = None
        self._cord_path = QPainterPath()
        self._needles.clear()
        self._holly_points.clear()
        self._bulbs.clear()

        if width <= 4:
            return

        w = float(width)
        swag_count = max(4, int(round(w / 118.0)))
        swag_w = w / swag_count

        # Swag drape stays in the upper half (y = 1.8 .. 6.7) so holly clusters
        # cascade downward unclipped and fairy bulbs hang cleanly below the cord.
        y_top = 1.8
        y_ctrl = 11.6  # quadratic Bezier vertex reaches y = 0.5*(1.8 + 11.6) = 6.7

        self._cord_path.moveTo(0.0, y_top)
        bulb_idx = 0
        for s in range(swag_count):
            x0 = s * swag_w
            x1 = (s + 1) * swag_w
            xm = 0.5 * (x0 + x1)
            self._cord_path.quadTo(xm, y_ctrl, x1, y_top)

            # Layered pine needles along the draped evergreen bough
            needle_steps = 18
            for n in range(1, needle_steps):
                u = n / needle_steps
                inv = 1.0 - u
                cx = inv * inv * x0 + 2.0 * inv * u * xm + u * u * x1
                cy = inv * inv * y_top + 2.0 * inv * u * y_ctrl + u * u * y_top
                # Tangent vector along quadratic Bezier
                tx = 2.0 * inv * (xm - x0) + 2.0 * u * (x1 - xm)
                ty = 2.0 * inv * (y_ctrl - y_top) + 2.0 * u * (y_top - y_ctrl)
                base_ang = math.atan2(ty, tx)
                # Two opposing evergreen needles per node + occasional frost tip
                for side in (-1.0, 1.0):
                    ang = base_ang + side * (0.68 + 0.16 * ((n + s) % 3))
                    length = 3.0 + 1.05 * ((n * 3 + s) % 2)
                    nx = cx + math.cos(ang) * length
                    ny = cy + math.sin(ang) * length
                    shade = 3 if ((n * 5 + s * 3) % 11 == 0 and side > 0) else ((n + s) % 3)
                    self._needles.append((cx, cy, nx, ny, shade))

            # Downward-cascading holly cluster at interior swag pinch points
            if s > 0:
                rot = 180.0 + (-5.5 if (s % 2 == 0) else 5.5)
                self._holly_points.append((x0, y_top + 2.4, rot))

            # 4 fairy bulbs gracefully spaced below each swag curve
            for u in (0.18, 0.39, 0.61, 0.82):
                inv = 1.0 - u
                bx = inv * inv * x0 + 2.0 * inv * u * xm + u * u * x1
                cord_y = inv * inv * y_top + 2.0 * inv * u * y_ctrl + u * u * y_top
                radius = 2.15 if (bulb_idx % 3 != 0) else 2.35
                # Place bulb center so its dark-green socket cap meets the cord cleanly
                by = min(self.GARLAND_HEIGHT - 4.4, cord_y + radius * 1.65 + 0.45)
                color = _GARLAND_BULB_COLORS[bulb_idx % len(_GARLAND_BULB_COLORS)]
                phase = bulb_idx * 0.92 + (s * 0.45)
                speed = 1.85 + 0.35 * (bulb_idx % 4)
                self._bulbs.append(_GarlandBulb(bx, by, cord_y, color, phase, speed, radius))
                bulb_idx += 1

    def _ensure_static_pixmap(self, width: int, height: int, dpr: float) -> QPixmap:
        """Cache the static pine garland, tinsel, holly clusters, and bulb leads."""
        safe_dpr = max(1.0, float(dpr))
        if (
            self._static_pixmap is not None
            and width == self._cached_width
            and abs(safe_dpr - self._cached_dpr) < 0.01
        ):
            return self._static_pixmap

        if width != self._cached_width:
            self._rebuild_geometry(width)
        self._cached_dpr = safe_dpr

        pw = max(1, int(math.ceil(width * safe_dpr)))
        ph = max(1, int(math.ceil(height * safe_dpr)))
        pix = QPixmap(pw, ph)
        pix.setDevicePixelRatio(safe_dpr)
        pix.fill(Qt.GlobalColor.transparent)

        p = QPainter(pix)
        try:
            if not p.isActive():
                return pix
            p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
            p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)

            # Soft dark-winter top vignette fading transparently into header below
            bg_grad = QLinearGradient(0.0, 0.0, 0.0, float(height))
            bg_grad.setColorAt(0.0, QColor(4, 14, 20, 175))
            bg_grad.setColorAt(0.58, QColor(5, 18, 24, 96))
            bg_grad.setColorAt(1.0, QColor(4, 14, 20, 0))
            p.fillRect(QRectF(0.0, 0.0, float(width), float(height)), bg_grad)

            # Hairline top frost sheen
            p.setPen(QPen(QColor(215, 245, 255, 34), 1.0))
            p.drawLine(QPointF(0.0, 0.5), QPointF(float(width), 0.5))

            # Evergreen pine needles + subtle frost-tipped highlights
            needle_pens = (
                QPen(QColor(14, 72, 44, 225), 1.4, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap),
                QPen(QColor(26, 118, 68, 220), 1.15, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap),
                QPen(QColor(50, 152, 96, 185), 0.95, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap),
                QPen(QColor(178, 228, 238, 130), 0.85, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap),
            )
            for cx, cy, nx, ny, shade in self._needles:
                p.setPen(needle_pens[shade])
                p.drawLine(QPointF(cx, cy), QPointF(nx, ny))

            # Dark evergreen wire core + shimmering warm gold tinsel weave
            wire_pen = QPen(QColor(11, 50, 32, 242), 2.0, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap)
            p.setPen(wire_pen)
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.drawPath(self._cord_path)

            tinsel_pen = QPen(QColor(255, 224, 140, 102), 0.85, Qt.PenStyle.DashLine, Qt.PenCapStyle.RoundCap)
            tinsel_pen.setDashPattern([2.5, 4.0])
            p.setPen(tinsel_pen)
            p.drawPath(self._cord_path)

            # Tiny antique-brass leads connecting each bulb socket cleanly to the cord
            socket_pen = QPen(QColor(186, 160, 102, 225), 1.15, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap)
            p.setPen(socket_pen)
            for b in self._bulbs:
                lead_end = max(b.cord_y + 0.6, b.y - b.radius * 1.15)
                p.drawLine(QPointF(b.x, b.cord_y), QPointF(b.x, lead_end))

            # Downward-cascading holly accents at swag pinch points (completely unclipped)
            assets = _get_christmas_assets()
            draw_holly = getattr(assets, "draw_holly_cluster", None) if assets is not None else None
            for hx, hy, rot in self._holly_points:
                if draw_holly is not None:
                    try:
                        draw_holly(p, hx, hy, scale=0.33, rotation_deg=rot, alpha=240)
                        continue
                    except Exception:
                        pass
                _fallback_draw_holly_cluster(p, hx, hy, scale=0.33, rotation_deg=rot, alpha=240)
        finally:
            p.end()

        self._static_pixmap = pix
        return pix

    # ------------------------------------------------------------------
    # Qt events & rendering
    # ------------------------------------------------------------------

    def resizeEvent(self, event: Any) -> None:
        super().resizeEvent(event)
        if self.width() != self._cached_width:
            self._rebuild_geometry(self.width())

    def showEvent(self, event: Any) -> None:
        super().showEvent(event)
        if self._enabled and not self._timer.isActive():
            self._last_t = time.perf_counter()
            self._timer.start()

    def hideEvent(self, event: Any) -> None:
        super().hideEvent(event)
        if self._timer.isActive():
            self._timer.stop()
            self._last_t = None

    def closeEvent(self, event: Any) -> None:
        self.stop()
        super().closeEvent(event)

    def _on_tick(self) -> None:
        if not self._enabled or not self.isVisible():
            return
        now = time.perf_counter()
        if self._last_t is None:
            dt = 0.016
        else:
            dt = _clamp(now - self._last_t, 0.0, 0.05)
        self._last_t = now
        self._time += dt
        self.update()

    def paintEvent(self, event: Any) -> None:
        if not self._enabled or self.width() <= 2 or self.height() <= 2:
            return

        w = self.width()
        h = self.height()
        dpr = float(self.devicePixelRatioF()) if hasattr(self, "devicePixelRatioF") else 1.0
        static_pix = self._ensure_static_pixmap(w, h, dpr)

        painter = QPainter(self)
        if not painter.isActive():
            return
        try:
            painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
            painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)

            # Blit pre-rendered pine garland, tinsel, leads & holly clusters in one draw call
            painter.drawPixmap(0, 0, static_pix)

            assets = _get_christmas_assets()
            draw_bulb = getattr(assets, "draw_fairy_bulb", None) if assets is not None else None

            # Twinkling multi-color Christmas fairy lights (dynamic layer)
            t = self._time
            sin = math.sin
            for idx, b in enumerate(self._bulbs):
                # Smooth traveling shimmer wave + individual breathing
                breath = 0.5 + 0.5 * sin(t * b.speed + b.phase)
                wave = 0.5 + 0.5 * sin(t * 1.45 - idx * 0.42)
                intensity = 0.44 + 0.38 * breath + 0.28 * wave

                if draw_bulb is not None:
                    try:
                        draw_bulb(painter, b.x, b.y, b.radius, b.color, intensity=intensity)
                        continue
                    except Exception:
                        pass
                _fallback_draw_fairy_bulb(painter, b.x, b.y, b.radius, b.color, intensity=intensity)
        finally:
            painter.end()
