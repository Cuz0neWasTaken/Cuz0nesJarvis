"""High-craft procedural Christmas vector and cached QPixmap assets for PyQt6.

Provides crisp, anti-aliased festive drawing primitives and LRU-cached
snowflake sprites designed for 60fps HUD overlays, ornaments, garlands,
snow-capped panels, and application icons.
"""

from __future__ import annotations

import functools
import math
from typing import Union

from PyQt6.QtCore import QPointF, QRect, QRectF, Qt
from PyQt6.QtGui import (
    QBrush,
    QColor,
    QConicalGradient,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QPolygonF,
    QRadialGradient,
)

__all__ = [
    "draw_snowflake",
    "get_snowflake_pixmap",
    "draw_holly_cluster",
    "draw_ornament_cap",
    "draw_christmas_star",
    "draw_fairy_bulb",
    "draw_snow_cap",
    "build_christmas_icon_pixmap",
]

ColorLike = Union[QColor, str, None]


# ---------------------------------------------------------------------------
# Internal color & math helpers
# ---------------------------------------------------------------------------


def _clamp(value: float, lo: float, hi: float) -> float:
    if not math.isfinite(value):
        return lo
    if value < lo:
        return lo
    if value > hi:
        return hi
    return value


def _is_finite_numbers(*values: float) -> bool:
    return all(math.isfinite(v) for v in values)


def _shade_harmonic(color: QColor, darkness: float = 0.48, alpha: int | None = None) -> QColor:
    """Derive a rich, hue-preserving deep shadow tone for any tint (gold, ice, ruby, emerald)."""
    h, s, v, a = color.getHsvF()
    d = _clamp(darkness, 0.0, 0.92)
    out_a = _clamp_byte(color.alpha() if alpha is None else alpha)
    if h < 0.0:
        # Achromatic white/silver -> cool glacial slate-blue shadow
        return _blend_color(color, QColor("#385878"), d * 0.85, alpha=out_a)
    # Shift warm yellows gently toward amber-gold while keeping blues/reds/greens pure
    hue_shift = -0.032 * d if 0.09 <= h <= 0.18 else 0.0
    new_h = (h + hue_shift) % 1.0
    new_s = _clamp(s + (1.0 - s) * (0.45 * d), 0.0, 1.0)
    new_v = _clamp(v * (1.0 - 0.62 * d), 0.08, 1.0)
    out = QColor.fromHsvF(new_h, new_s, new_v, out_a / 255.0)
    return out


def _clamp_byte(value: float) -> int:
    return int(_clamp(round(value), 0, 255))


def _to_qcolor(
    color: ColorLike,
    default: str = "#e8f8ff",
    alpha: int | None = None,
) -> QColor:
    if isinstance(color, QColor):
        q = QColor(color)
    elif isinstance(color, str) and color:
        q = QColor(color)
    else:
        q = QColor(default)

    if not q.isValid():
        q = QColor(default)
    if alpha is not None:
        q.setAlpha(_clamp_byte(alpha))
    return q


def _blend_color(c1: QColor, c2: QColor, t: float, alpha: int | None = None) -> QColor:
    u = _clamp(t, 0.0, 1.0)
    r = _clamp_byte(c1.red() + (c2.red() - c1.red()) * u)
    g = _clamp_byte(c1.green() + (c2.green() - c1.green()) * u)
    b = _clamp_byte(c1.blue() + (c2.blue() - c1.blue()) * u)
    if alpha is None:
        a = _clamp_byte(c1.alpha() + (c2.alpha() - c1.alpha()) * u)
    else:
        a = _clamp_byte(alpha)
    return QColor(r, g, b, a)


def _with_alpha(color: QColor, alpha: int) -> QColor:
    c = QColor(color)
    c.setAlpha(_clamp_byte(alpha))
    return c


def _make_pen(
    color: QColor,
    width: float,
    cap: Qt.PenCapStyle = Qt.PenCapStyle.RoundCap,
    join: Qt.PenJoinStyle = Qt.PenJoinStyle.RoundJoin,
) -> QPen:
    pen = QPen(color)
    pen.setWidthF(max(0.4, width))
    pen.setCapStyle(cap)
    pen.setJoinStyle(join)
    return pen


def _regular_polygon(radius: float, sides: int = 6, angle_offset_deg: float = 0.0) -> QPolygonF:
    pts = []
    step = (2.0 * math.pi) / sides
    offset = math.radians(angle_offset_deg)
    for i in range(sides):
        ang = offset + i * step
        pts.append(QPointF(math.cos(ang) * radius, math.sin(ang) * radius))
    return QPolygonF(pts)


# ---------------------------------------------------------------------------
# Snowflake crystal geometries (variants 0..5)
# ---------------------------------------------------------------------------


def _draw_arm_v_branch(
    painter: QPainter,
    y_pos: float,
    length: float,
    angle_deg: float = 55.0,
) -> None:
    """Draw a symmetric V-pair branching upward along the -Y crystal axis."""
    rad = math.radians(angle_deg)
    dx = math.sin(rad) * length
    dy = -math.cos(rad) * length
    origin = QPointF(0.0, y_pos)
    painter.drawLine(origin, QPointF(-dx, y_pos + dy))
    painter.drawLine(origin, QPointF(dx, y_pos + dy))


def _draw_diamond(painter: QPainter, cy: float, half_w: float, half_h: float) -> None:
    poly = QPolygonF(
        [
            QPointF(0.0, cy - half_h),
            QPointF(half_w, cy),
            QPointF(0.0, cy + half_h),
            QPointF(-half_w, cy),
        ]
    )
    painter.drawPolygon(poly)


def _draw_snowflake_arm_variant(
    painter: QPainter,
    radius: float,
    detail: int,
    variant: int,
    main_color: QColor,
    core_white: QColor,
    stroke_w: float,
) -> None:
    """Render a single arm along the negative Y axis (0, 0) -> (0, -radius)."""
    v = variant % 6
    main_pen = _make_pen(main_color, stroke_w)
    fine_pen = _make_pen(_with_alpha(main_color, int(main_color.alpha() * 0.88)), stroke_w * 0.72)
    glint_pen = _make_pen(_with_alpha(core_white, int(main_color.alpha() * 0.82)), max(0.45, stroke_w * 0.42))

    if v == 0:
        # Variant 0: Classic Dendrite
        painter.setPen(main_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))

        if detail >= 1:
            painter.setPen(fine_pen)
            _draw_arm_v_branch(painter, -radius * 0.56, radius * 0.34, 56.0)
        if detail >= 2:
            _draw_arm_v_branch(painter, -radius * 0.32, radius * 0.26, 58.0)
            _draw_arm_v_branch(painter, -radius * 0.78, radius * 0.20, 52.0)
        if detail >= 3:
            # Secondary symmetric dendritic sub-twigs & diamond crystal tip
            sub_pen = _make_pen(_with_alpha(main_color, int(main_color.alpha() * 0.76)), stroke_w * 0.50)
            painter.setPen(sub_pen)
            rad = math.radians(56.0)
            for side in (-1.0, 1.0):
                bx = side * math.sin(rad) * radius * 0.19
                by = -radius * 0.56 - math.cos(rad) * radius * 0.19
                painter.drawLine(
                    QPointF(bx, by),
                    QPointF(bx + side * radius * 0.075, by - radius * 0.085),
                )
                painter.drawLine(
                    QPointF(bx, by),
                    QPointF(bx - side * radius * 0.015, by - radius * 0.095),
                )
            painter.setPen(glint_pen)
            painter.drawLine(QPointF(0.0, -radius * 0.14), QPointF(0.0, -radius * 0.94))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(_with_alpha(core_white, int(main_color.alpha() * 0.88)))
            _draw_diamond(painter, -radius * 0.94, stroke_w * 1.05, stroke_w * 1.55)

    elif v == 1:
        # Variant 1: Stellar Plate (broad spear arm + faceted crystal plate notches)
        spear = QPolygonF(
            [
                QPointF(0.0, -radius),
                QPointF(radius * 0.11, -radius * 0.74),
                QPointF(radius * 0.055, -radius * 0.44),
                QPointF(radius * 0.13, -radius * 0.30),
                QPointF(0.0, -radius * 0.16),
                QPointF(-radius * 0.13, -radius * 0.30),
                QPointF(-radius * 0.055, -radius * 0.44),
                QPointF(-radius * 0.11, -radius * 0.74),
            ]
        )
        painter.setPen(_make_pen(main_color, stroke_w * 0.75))
        painter.setBrush(_with_alpha(main_color, int(main_color.alpha() * 0.34)))
        painter.drawPolygon(spear)

        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.setPen(main_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))
        if detail >= 2:
            painter.setPen(fine_pen)
            _draw_arm_v_branch(painter, -radius * 0.62, radius * 0.24, 54.0)
        if detail >= 3:
            painter.setPen(glint_pen)
            painter.drawLine(QPointF(0.0, -radius * 0.18), QPointF(0.0, -radius * 0.92))

    elif v == 2:
        # Variant 2: Fernlike Star (feathery multi-tier tapering fronds)
        painter.setPen(main_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))
        tiers = (
            [(0.45, 0.28), (0.72, 0.20)]
            if detail <= 1
            else [(0.30, 0.22), (0.48, 0.31), (0.65, 0.26), (0.80, 0.16)]
            if detail == 2
            else [(0.26, 0.19), (0.40, 0.28), (0.54, 0.32), (0.68, 0.25), (0.80, 0.17), (0.90, 0.10)]
        )
        taper_pen = _make_pen(_with_alpha(main_color, int(main_color.alpha() * 0.80)), stroke_w * 0.56)
        for idx, (frac, length_frac) in enumerate(tiers):
            painter.setPen(fine_pen if idx < len(tiers) - 2 else taper_pen)
            _draw_arm_v_branch(painter, -radius * frac, radius * length_frac, 60.0)
        if detail >= 3:
            painter.setPen(glint_pen)
            painter.drawLine(QPointF(0.0, -radius * 0.10), QPointF(0.0, -radius * 0.96))

    elif v == 3:
        # Variant 3: Lacy Frost (delicate scrolled forks, cross-bridges, frost pearls)
        painter.setPen(main_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius * 0.94))
        painter.setPen(fine_pen)
        _draw_arm_v_branch(painter, -radius * 0.42, radius * 0.28, 60.0)
        _draw_arm_v_branch(painter, -radius * 0.72, radius * 0.24, 48.0)

        if detail >= 2:
            # Tiny outer fork tips
            painter.setBrush(_with_alpha(core_white, int(main_color.alpha() * 0.82)))
            painter.setPen(Qt.PenStyle.NoPen)
            pearl_r = max(0.9, radius * 0.055)
            painter.drawEllipse(QPointF(0.0, -radius * 0.94), pearl_r, pearl_r)
            if detail >= 3:
                rad = math.radians(48.0)
                px = math.sin(rad) * radius * 0.24
                py = -radius * 0.72 - math.cos(rad) * radius * 0.24
                sub_r = pearl_r * 0.72
                painter.drawEllipse(QPointF(-px, py), sub_r, sub_r)
                painter.drawEllipse(QPointF(px, py), sub_r, sub_r)

    elif v == 4:
        # Variant 4: Jeweled Hex (ornate faceted lozenges along each arm)
        painter.setPen(main_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))

        painter.setPen(_make_pen(main_color, stroke_w * 0.72))
        painter.setBrush(_with_alpha(core_white, int(main_color.alpha() * 0.30)))
        _draw_diamond(painter, -radius * 0.56, radius * 0.11, radius * 0.16)

        if detail >= 2:
            _draw_diamond(painter, -radius * 0.86, radius * 0.07, radius * 0.13)
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.setPen(fine_pen)
            _draw_arm_v_branch(painter, -radius * 0.38, radius * 0.25, 58.0)
        if detail >= 3:
            painter.setPen(glint_pen)
            painter.drawLine(QPointF(0.0, -radius * 0.15), QPointF(0.0, -radius * 0.95))

    else:
        # Variant 5: Delicate Needle (glacial spear needles with crisp trident tips)
        needle_pen = _make_pen(main_color, max(0.55, stroke_w * 0.78))
        painter.setPen(needle_pen)
        painter.drawLine(QPointF(0.0, 0.0), QPointF(0.0, -radius))
        painter.setPen(fine_pen)
        _draw_arm_v_branch(painter, -radius * 0.76, radius * 0.22, 34.0)
        if detail >= 2:
            _draw_arm_v_branch(painter, -radius * 0.44, radius * 0.19, 44.0)
        if detail >= 3:
            _draw_arm_v_branch(painter, -radius * 0.60, radius * 0.15, 40.0)
            painter.setPen(glint_pen)
            painter.drawLine(QPointF(0.0, -radius * 0.10), QPointF(0.0, -radius * 0.98))


def draw_snowflake(
    painter: QPainter,
    x: float,
    y: float,
    radius: float,
    rotation_deg: float = 0.0,
    alpha: int = 220,
    color: ColorLike = None,
    detail: int = 2,
    variant: int = 0,
) -> None:
    """Draw a 6-fold symmetric crystalline snowflake with glow and faceted core.

    Args:
        painter: Active PyQt6 QPainter.
        x: Center X coordinate.
        y: Center Y coordinate.
        radius: Outer tip radius in pixels.
        rotation_deg: Clockwise rotation in degrees.
        alpha: Opacity from 0 to 255.
        color: Crystal tint (`QColor`, hex string, or None for glacial ice-white).
        detail: Geometry fidelity level (1=minimal, 2=balanced, 3=ornate).
        variant: Crystal geometry index (0..5).
    """
    a = _clamp_byte(alpha)
    if not _is_finite_numbers(x, y, radius, rotation_deg) or radius <= 0.5 or a <= 0:
        return

    lvl = int(_clamp(detail, 1, 3))
    v = int(variant) % 6
    base = _to_qcolor(color, default="#e8f8ff", alpha=a)
    white_glint = _blend_color(base, QColor("#ffffff"), 0.72, alpha=a)

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.translate(float(x), float(y))
        painter.rotate(float(rotation_deg))

        # Subtle glacial halo behind the crystal
        if lvl >= 2 and radius >= 5.0:
            halo_r = radius * 1.18
            halo = QRadialGradient(QPointF(0.0, 0.0), halo_r)
            halo.setColorAt(0.0, _with_alpha(white_glint, int(a * 0.24)))
            halo.setColorAt(0.55, _with_alpha(base, int(a * 0.11)))
            halo.setColorAt(1.0, _with_alpha(base, 0))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(halo))
            painter.drawEllipse(QPointF(0.0, 0.0), halo_r, halo_r)

        stroke_w = _clamp(radius * 0.085, 0.75, 4.2)

        # Interlocking hexagonal web rings for plate / lacy / jeweled geometries
        if v == 1:
            plate_r = radius * 0.38
            painter.setPen(_make_pen(_with_alpha(base, int(a * 0.85)), stroke_w * 0.75))
            painter.setBrush(_with_alpha(base, int(a * 0.24)))
            painter.drawPolygon(_regular_polygon(plate_r, 6, 30.0))
        elif v == 3 and lvl >= 2:
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.setPen(_make_pen(_with_alpha(base, int(a * 0.70)), stroke_w * 0.62))
            painter.drawPolygon(_regular_polygon(radius * 0.34, 6, 30.0))
            if lvl >= 3:
                painter.drawPolygon(_regular_polygon(radius * 0.58, 6, 0.0))
        elif v == 4:
            painter.setBrush(_with_alpha(base, int(a * 0.20)))
            painter.setPen(_make_pen(_with_alpha(base, int(a * 0.86)), stroke_w * 0.72))
            painter.drawPolygon(_regular_polygon(radius * 0.30, 6, 30.0))
            if lvl >= 2:
                painter.setBrush(Qt.BrushStyle.NoBrush)
                painter.drawPolygon(_regular_polygon(radius * 0.44, 6, 0.0))

        # 6-fold crystal arms
        for i in range(6):
            painter.save()
            painter.rotate(i * 60.0)
            _draw_snowflake_arm_variant(
                painter=painter,
                radius=radius,
                detail=lvl,
                variant=v,
                main_color=base,
                core_white=white_glint,
                stroke_w=stroke_w,
            )
            painter.restore()

        # Diamond / hexagonal center crystal core
        core_r = max(1.4, radius * (0.20 if v in (1, 4) else 0.16))
        core_grad = QRadialGradient(QPointF(0.0, 0.0), core_r * 1.2)
        core_grad.setColorAt(0.0, _with_alpha(QColor("#ffffff"), int(a * 0.96)))
        core_grad.setColorAt(0.65, _with_alpha(base, int(a * 0.72)))
        core_grad.setColorAt(1.0, _with_alpha(base, int(a * 0.35)))

        painter.setPen(_make_pen(_with_alpha(white_glint, int(a * 0.92)), max(0.6, stroke_w * 0.65)))
        painter.setBrush(QBrush(core_grad))
        painter.drawPolygon(_regular_polygon(core_r, 6, 30.0))

        if lvl >= 2:
            inner_r = core_r * 0.48
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(_with_alpha(QColor("#ffffff"), int(a * 0.92)))
            painter.drawPolygon(_regular_polygon(inner_r, 6, 0.0))
    finally:
        painter.restore()


@functools.lru_cache(maxsize=128)
def _get_snowflake_pixmap_cached(
    px: int,
    v: int,
    tint_key: str,
) -> QPixmap:
    detail = 1 if px < 18 else (2 if px < 42 else 3)

    pixmap = QPixmap(px, px)
    pixmap.fill(Qt.GlobalColor.transparent)

    painter = QPainter(pixmap)
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
        center = px * 0.5
        radius = px * 0.41
        draw_snowflake(
            painter=painter,
            x=center,
            y=center,
            radius=radius,
            rotation_deg=0.0,
            alpha=245,
            color=tint_key,
            detail=detail,
            variant=v,
        )
    finally:
        painter.end()

    return pixmap


def get_snowflake_pixmap(
    size: int,
    variant: int = 0,
    tint: str = "#e8f8ff",
) -> QPixmap:
    """Return an LRU-cached transparent QPixmap of one of 6 snowflake geometries.

    Variants:
        0: Classic dendrite
        1: Stellar plate
        2: Fernlike star
        3: Lacy frost
        4: Jeweled hex
        5: Delicate needle
    """
    px = max(6, int(round(size))) if math.isfinite(float(size)) else 24
    v = int(variant) % 6
    norm_tint = _to_qcolor(tint, default="#e8f8ff", alpha=255).name(QColor.NameFormat.HexRgb).lower()
    return _get_snowflake_pixmap_cached(px, v, norm_tint)


get_snowflake_pixmap.cache_info = _get_snowflake_pixmap_cached.cache_info  # type: ignore[attr-defined]
get_snowflake_pixmap.cache_clear = _get_snowflake_pixmap_cached.cache_clear  # type: ignore[attr-defined]


# ---------------------------------------------------------------------------
# Holly leaf & berry cluster
# ---------------------------------------------------------------------------


def _build_holly_leaf_path(length: float = 24.0, half_width: float = 9.5) -> QPainterPath:
    """Construct a curved, spine-tipped scalloped holly leaf along +X."""
    p = QPainterPath()
    p.moveTo(0.0, 0.0)
    # Upper serrated scalloped edge (3 concave bites + sharp spines)
    p.quadTo(length * 0.14, -half_width * 0.92, length * 0.28, -half_width * 0.72)
    p.quadTo(length * 0.44, -half_width * 0.42, length * 0.56, -half_width * 1.00)
    p.quadTo(length * 0.70, -half_width * 0.46, length * 0.82, -half_width * 0.62)
    p.quadTo(length * 0.91, -half_width * 0.18, length, 0.0)
    # Lower serrated scalloped edge mirroring back to stem
    p.quadTo(length * 0.91, half_width * 0.22, length * 0.82, half_width * 0.64)
    p.quadTo(length * 0.70, half_width * 0.48, length * 0.56, half_width * 1.02)
    p.quadTo(length * 0.44, half_width * 0.44, length * 0.28, half_width * 0.74)
    p.quadTo(length * 0.14, half_width * 0.94, 0.0, 0.0)
    p.closeSubpath()
    return p


def _draw_single_holly_leaf(
    painter: QPainter,
    angle_deg: float,
    length: float,
    half_width: float,
    flip_y: bool = False,
) -> None:
    painter.save()
    try:
        painter.rotate(angle_deg)
        if flip_y:
            painter.scale(1.0, -1.0)

        leaf_path = _build_holly_leaf_path(length=length, half_width=half_width)

        # Soft grounding shadow
        painter.save()
        painter.translate(0.7, 1.3)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(0, 14, 8, 95))
        painter.drawPath(leaf_path)
        painter.restore()

        # Deep emerald base gradient
        base_grad = QLinearGradient(0.0, -half_width, length, half_width)
        base_grad.setColorAt(0.0, QColor("#0a4a2a"))
        base_grad.setColorAt(0.45, QColor("#187c45"))
        base_grad.setColorAt(0.82, QColor("#116236"))
        base_grad.setColorAt(1.0, QColor("#093d22"))
        painter.setBrush(QBrush(base_grad))
        painter.setPen(_make_pen(QColor("#062b17"), 0.85))
        painter.drawPath(leaf_path)

        # Glossy lit upper half for folded 3D botanical realism
        painter.save()
        painter.setClipPath(leaf_path)
        lit_grad = QLinearGradient(0.0, -half_width, 0.0, 0.5)
        lit_grad.setColorAt(0.0, QColor(140, 245, 175, 92))
        lit_grad.setColorAt(0.6, QColor(65, 195, 115, 58))
        lit_grad.setColorAt(1.0, QColor(20, 100, 55, 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(lit_grad))
        painter.drawRect(QRectF(0.0, -half_width * 1.1, length * 1.05, half_width * 1.15))

        # Darker lower-half fold shadow
        shade_grad = QLinearGradient(0.0, 0.0, 0.0, half_width)
        shade_grad.setColorAt(0.0, QColor(3, 28, 15, 85))
        shade_grad.setColorAt(1.0, QColor(3, 28, 15, 18))
        painter.setBrush(QBrush(shade_grad))
        painter.drawRect(QRectF(0.0, 0.0, length * 1.05, half_width * 1.15))

        # Lighter golden-emerald central midrib & lateral veins
        vein_pen = _make_pen(QColor(134, 224, 156, 175), 0.85)
        painter.setPen(vein_pen)
        painter.drawLine(QPointF(1.2, 0.0), QPointF(length * 0.92, 0.0))

        sub_vein_pen = _make_pen(QColor(134, 224, 156, 120), 0.55)
        painter.setPen(sub_vein_pen)
        for start_f, end_f, y_f in (
            (0.20, 0.30, -0.56),
            (0.20, 0.30, 0.56),
            (0.42, 0.55, -0.74),
            (0.42, 0.55, 0.74),
            (0.66, 0.79, -0.46),
            (0.66, 0.79, 0.46),
        ):
            painter.drawLine(
                QPointF(length * start_f, 0.0),
                QPointF(length * end_f, half_width * y_f),
            )
        # Crisp glossy botanical rim glint along upper scalloped contour
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.setPen(_make_pen(QColor(175, 250, 200, 90), 0.7))
        painter.drawPath(leaf_path)
        painter.restore()
    finally:
        painter.restore()


def _draw_holly_berry(painter: QPainter, bx: float, by: float, r: float) -> None:
    # Subtle drop shadow
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(18, 2, 6, 125))
    painter.drawEllipse(QPointF(bx + r * 0.14, by + r * 0.22), r * 1.02, r * 1.02)

    # Glossy ruby sphere gradient
    grad = QRadialGradient(QPointF(bx - r * 0.30, by - r * 0.32), r * 1.35)
    grad.setColorAt(0.0, QColor("#ff7088"))
    grad.setColorAt(0.28, QColor("#e61c3d"))
    grad.setColorAt(0.72, QColor("#a30d27"))
    grad.setColorAt(1.0, QColor("#570413"))
    painter.setBrush(QBrush(grad))
    painter.setPen(_make_pen(QColor("#4a0310"), 0.55))
    painter.drawEllipse(QPointF(bx, by), r, r)

    # Warm lower-right rim bounce
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(255, 150, 165, 62))
    painter.drawEllipse(QPointF(bx + r * 0.28, by + r * 0.28), r * 0.32, r * 0.24)

    # Tiny botanical blossom calyx dot on lower-right face
    painter.setBrush(QColor(54, 4, 14, 155))
    painter.drawEllipse(QPointF(bx + r * 0.26, by + r * 0.36), r * 0.12, r * 0.10)

    # Crisp white specular highlight
    painter.setBrush(QColor(255, 255, 255, 240))
    painter.drawEllipse(QPointF(bx - r * 0.32, by - r * 0.32), r * 0.27, r * 0.19)
    painter.setBrush(QColor(255, 255, 255, 170))
    painter.drawEllipse(QPointF(bx - r * 0.10, by - r * 0.46), r * 0.10, r * 0.08)


def draw_holly_cluster(
    painter: QPainter,
    x: float,
    y: float,
    scale: float = 1.0,
    rotation_deg: float = 0.0,
    alpha: int = 255,
) -> None:
    """Draw a glossy dark-emerald serrated holly leaf trio with 3 ruby berries."""
    a = _clamp_byte(alpha)
    if not _is_finite_numbers(x, y, scale, rotation_deg) or scale <= 0.01 or a <= 0:
        return

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setOpacity(painter.opacity() * (a / 255.0))
        painter.translate(float(x), float(y))
        painter.rotate(float(rotation_deg))
        painter.scale(float(scale), float(scale))

        # Accent rear leaf + two prominent splayed holly leaves
        _draw_single_holly_leaf(painter, angle_deg=-92.0, length=16.5, half_width=6.6, flip_y=False)
        _draw_single_holly_leaf(painter, angle_deg=-152.0, length=23.5, half_width=9.2, flip_y=True)
        _draw_single_holly_leaf(painter, angle_deg=-28.0, length=23.5, half_width=9.2, flip_y=False)

        # Trio of glossy ruby berries centered at the stem hub
        _draw_holly_berry(painter, -3.4, 1.5, 3.7)
        _draw_holly_berry(painter, 3.4, 1.5, 3.7)
        _draw_holly_berry(painter, 0.0, -3.1, 4.0)
    finally:
        painter.restore()


# ---------------------------------------------------------------------------
# Metallic gold Christmas ornament cap
# ---------------------------------------------------------------------------


def draw_ornament_cap(
    painter: QPainter,
    cx: float,
    top_y: float,
    width: float,
    height: float,
    gold_color: ColorLike = "#ffd166",
    glow: float = 1.0,
) -> None:
    """Draw a ribbed metallic gold Christmas bauble crown and delicate hanging loop."""
    if not _is_finite_numbers(cx, top_y, width, height, glow) or width <= 1.0 or height <= 1.0:
        return

    g_amt = _clamp(glow, 0.0, 2.0)
    base_gold = _to_qcolor(gold_color, default="#ffd166", alpha=255)
    dark_bronze = _shade_harmonic(base_gold, darkness=0.78, alpha=255)
    mid_bronze = _shade_harmonic(base_gold, darkness=0.42, alpha=255)
    bright_champagne = _blend_color(base_gold, QColor("#fff7db"), 0.76, alpha=255)

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)

        # Warm ambient golden elliptical halo behind crown (scaled so gradient reaches 0 at rim)
        if g_amt > 0.01:
            halo_rx = max(width, height) * 0.96
            halo_ry = halo_rx * 0.78
            halo_cy = top_y + height * 0.35
            painter.save()
            painter.translate(cx, halo_cy)
            painter.scale(1.0, halo_ry / halo_rx)
            halo = QRadialGradient(QPointF(0.0, 0.0), halo_rx)
            halo.setColorAt(0.0, _with_alpha(bright_champagne, _clamp_byte(92 * min(g_amt, 1.4))))
            halo.setColorAt(0.42, _with_alpha(base_gold, _clamp_byte(44 * min(g_amt, 1.4))))
            halo.setColorAt(0.76, _with_alpha(base_gold, _clamp_byte(14 * min(g_amt, 1.4))))
            halo.setColorAt(1.0, _with_alpha(base_gold, 0))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(halo))
            painter.drawEllipse(QPointF(0.0, 0.0), halo_rx, halo_rx)
            painter.restore()

        # Delicate metallic golden hanging loop rising above top_y
        loop_r = max(2.5, min(width * 0.24, height * 0.46))
        loop_cy = top_y - loop_r * 0.78
        loop_rect = QRectF(cx - loop_r, loop_cy - loop_r, loop_r * 2.0, loop_r * 2.0)
        loop_w = max(1.4, min(width, height) * 0.11)

        # Subtle ring shadow + metallic gold wire + crisp upper-left specular arc
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.setPen(_make_pen(_with_alpha(dark_bronze, 195), loop_w + 1.1))
        painter.drawEllipse(loop_rect)

        ring_grad = QLinearGradient(loop_rect.left(), loop_rect.top(), loop_rect.right(), loop_rect.bottom())
        ring_grad.setColorAt(0.0, bright_champagne)
        ring_grad.setColorAt(0.42, base_gold)
        ring_grad.setColorAt(0.75, mid_bronze)
        ring_grad.setColorAt(1.0, bright_champagne)
        painter.setPen(QPen(QBrush(ring_grad), loop_w, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        painter.drawEllipse(loop_rect)

        painter.setPen(_make_pen(_with_alpha(QColor("#ffffff"), 165), max(0.55, loop_w * 0.34)))
        painter.drawArc(loop_rect, 110 * 16, 65 * 16)

        # Small eyelet pin collar joining loop to cap top
        pin_w = width * 0.26
        pin_h = max(2.0, height * 0.22)
        pin_rect = QRectF(cx - pin_w * 0.5, top_y - pin_h * 0.58, pin_w, pin_h)
        pin_grad = QLinearGradient(pin_rect.left(), top_y, pin_rect.right(), top_y)
        pin_grad.setColorAt(0.0, dark_bronze)
        pin_grad.setColorAt(0.35, bright_champagne)
        pin_grad.setColorAt(0.7, base_gold)
        pin_grad.setColorAt(1.0, dark_bronze)
        painter.setPen(_make_pen(dark_bronze, 0.7))
        painter.setBrush(QBrush(pin_grad))
        painter.drawRoundedRect(pin_rect, pin_h * 0.45, pin_h * 0.45)

        # Flared ribbed metallic crown body with scalloped bottom skirt
        top_half_w = width * 0.42
        bot_half_w = width * 0.50
        y0 = top_y
        y1 = top_y + height
        scallops = 6
        scallop_amp = max(1.2, height * 0.14)

        crown_path = QPainterPath()
        crown_path.moveTo(cx - top_half_w, y0 + height * 0.14)
        crown_path.quadTo(cx, y0 - height * 0.06, cx + top_half_w, y0 + height * 0.14)
        crown_path.lineTo(cx + bot_half_w, y1 - scallop_amp)

        # Scalloped crimped lower edge going right -> left
        step_x = (bot_half_w * 2.0) / scallops
        for i in range(scallops):
            rx = cx + bot_half_w - i * step_x
            lx = rx - step_x
            mx = (rx + lx) * 0.5
            crown_path.quadTo(mx, y1 + scallop_amp * 0.9, lx, y1 - scallop_amp)
        crown_path.closeSubpath()

        # Cylindrical specular gold gradient
        cyl_grad = QLinearGradient(cx - bot_half_w, y0, cx + bot_half_w, y0)
        cyl_grad.setColorAt(0.00, dark_bronze)
        cyl_grad.setColorAt(0.16, mid_bronze)
        cyl_grad.setColorAt(0.32, bright_champagne)
        cyl_grad.setColorAt(0.46, base_gold)
        cyl_grad.setColorAt(0.68, mid_bronze)
        cyl_grad.setColorAt(0.84, base_gold)
        cyl_grad.setColorAt(1.00, dark_bronze)

        painter.setBrush(QBrush(cyl_grad))
        painter.setPen(_make_pen(dark_bronze, 0.9))
        painter.drawPath(crown_path)

        # Vertical embossed flutes/ribs clipped inside crown (scale-proportional offset)
        painter.save()
        painter.setClipPath(crown_path)
        rib_w = max(0.7, width * 0.022)
        rib_off = max(0.75, width * 0.022)
        for i in range(1, scallops):
            frac = i / scallops
            tx = (cx - top_half_w) + (top_half_w * 2.0) * frac
            bx = (cx - bot_half_w) + (bot_half_w * 2.0) * frac
            painter.setPen(_make_pen(_with_alpha(dark_bronze, 138), rib_w))
            painter.drawLine(QPointF(tx, y0), QPointF(bx, y1))
            painter.setPen(_make_pen(_with_alpha(bright_champagne, 160), max(0.55, width * 0.016)))
            painter.drawLine(QPointF(tx + rib_off, y0), QPointF(bx + rib_off, y1))

        # Subtle contact shadow under eyelet collar + top bevel highlight sheen
        sheen = QLinearGradient(cx, y0, cx, y0 + height * 0.35)
        sheen.setColorAt(0.0, _with_alpha(QColor("#ffffff"), 130))
        sheen.setColorAt(1.0, _with_alpha(QColor("#ffffff"), 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(sheen))
        painter.drawRect(QRectF(cx - bot_half_w, y0, bot_half_w * 2.0, height * 0.34))
        painter.setBrush(_with_alpha(dark_bronze, 75))
        painter.drawEllipse(QPointF(cx, y0 + height * 0.06), pin_w * 0.56, max(1.0, height * 0.09))
        painter.restore()
    finally:
        painter.restore()


# ---------------------------------------------------------------------------
# Luminous Bethlehem Christmas star
# ---------------------------------------------------------------------------


def _build_4point_star_polygon(outer_r: float, inner_r: float, angle_offset_deg: float = 0.0) -> QPolygonF:
    pts = []
    offset = math.radians(angle_offset_deg)
    for i in range(8):
        r = outer_r if i % 2 == 0 else inner_r
        ang = offset + i * (math.pi / 4.0)
        pts.append(QPointF(math.cos(ang) * r, math.sin(ang) * r))
    return QPolygonF(pts)


def draw_christmas_star(
    painter: QPainter,
    cx: float,
    cy: float,
    outer_r: float,
    inner_r: float,
    rotation_deg: float = 0.0,
    color: ColorLike = "#ffd166",
    glow: float = 1.0,
) -> None:
    """Draw a luminous 4+4 point Bethlehem star with soft golden radial halo."""
    if not _is_finite_numbers(cx, cy, outer_r, inner_r, rotation_deg, glow) or outer_r <= 0.5:
        return

    ir = _clamp(inner_r, outer_r * 0.08, outer_r * 0.72)
    g_amt = _clamp(glow, 0.0, 2.0)
    base = _to_qcolor(color, default="#ffd166", alpha=255)
    deep_shade = _shade_harmonic(base, darkness=0.52, alpha=255)
    ivory_core = _blend_color(base, QColor("#ffffff"), 0.85, alpha=255)

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.translate(float(cx), float(cy))
        painter.rotate(float(rotation_deg))

        # Multi-layered radial luminous halo
        if g_amt > 0.01:
            halo_r = outer_r * (1.55 + 0.45 * min(g_amt, 1.4))
            halo = QRadialGradient(QPointF(0.0, 0.0), halo_r)
            halo.setColorAt(0.0, _with_alpha(ivory_core, _clamp_byte(175 * min(g_amt, 1.3))))
            halo.setColorAt(0.28, _with_alpha(base, _clamp_byte(115 * min(g_amt, 1.3))))
            halo.setColorAt(0.62, _with_alpha(base, _clamp_byte(40 * min(g_amt, 1.3))))
            halo.setColorAt(0.84, _with_alpha(base, _clamp_byte(12 * min(g_amt, 1.3))))
            halo.setColorAt(1.0, _with_alpha(base, 0))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(halo))
            painter.drawEllipse(QPointF(0.0, 0.0), halo_r, halo_r)

        # Tapered optical starlight diffraction cross-glint
        if g_amt > 0.25:
            glint_len = outer_r * 1.28
            glint_w = max(0.75, outer_r * 0.036)
            peak_a = _clamp_byte(145 * min(g_amt, 1.2))
            mid_a = _clamp_byte(48 * min(g_amt, 1.2))

            glint_grad_h = QLinearGradient(-glint_len, 0.0, glint_len, 0.0)
            glint_grad_h.setColorAt(0.0, _with_alpha(ivory_core, 0))
            glint_grad_h.setColorAt(0.22, _with_alpha(ivory_core, mid_a))
            glint_grad_h.setColorAt(0.5, _with_alpha(ivory_core, peak_a))
            glint_grad_h.setColorAt(0.78, _with_alpha(ivory_core, mid_a))
            glint_grad_h.setColorAt(1.0, _with_alpha(ivory_core, 0))
            painter.setPen(QPen(QBrush(glint_grad_h), glint_w, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
            painter.drawLine(QPointF(-glint_len, 0.0), QPointF(glint_len, 0.0))

            glint_grad_v = QLinearGradient(0.0, -glint_len, 0.0, glint_len)
            glint_grad_v.setColorAt(0.0, _with_alpha(ivory_core, 0))
            glint_grad_v.setColorAt(0.22, _with_alpha(ivory_core, mid_a))
            glint_grad_v.setColorAt(0.5, _with_alpha(ivory_core, peak_a))
            glint_grad_v.setColorAt(0.78, _with_alpha(ivory_core, mid_a))
            glint_grad_v.setColorAt(1.0, _with_alpha(ivory_core, 0))
            painter.setPen(QPen(QBrush(glint_grad_v), glint_w, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
            painter.drawLine(QPointF(0.0, -glint_len), QPointF(0.0, glint_len))

        # Secondary 4-point diagonal rays (rotated 45 deg)
        sec_outer = outer_r * 0.58
        sec_inner = ir * 0.66
        sec_poly = _build_4point_star_polygon(sec_outer, sec_inner, angle_offset_deg=45.0)
        sec_grad = QRadialGradient(QPointF(0.0, 0.0), sec_outer)
        sec_grad.setColorAt(0.0, ivory_core)
        sec_grad.setColorAt(0.55, base)
        sec_grad.setColorAt(1.0, deep_shade)
        painter.setPen(_make_pen(_with_alpha(deep_shade, 165), max(0.5, outer_r * 0.03)))
        painter.setBrush(QBrush(sec_grad))
        painter.drawPolygon(sec_poly)

        # Primary 4-point Bethlehem rays with crisp 3D faceted bevels
        pri_poly = _build_4point_star_polygon(outer_r, ir, angle_offset_deg=-90.0)
        pri_grad = QRadialGradient(QPointF(0.0, 0.0), outer_r)
        pri_grad.setColorAt(0.0, QColor("#ffffff"))
        pri_grad.setColorAt(0.32, ivory_core)
        pri_grad.setColorAt(0.75, base)
        pri_grad.setColorAt(1.0, deep_shade)
        painter.setPen(_make_pen(_with_alpha(ivory_core, 210), max(0.6, outer_r * 0.032)))
        painter.setBrush(QBrush(pri_grad))
        painter.drawPolygon(pri_poly)

        # Dual-sided faceted shading along alternating ray halves for jewel-like bevel depth
        painter.setPen(Qt.PenStyle.NoPen)
        for i in range(4):
            ang_tip = math.radians(-90.0 + i * 90.0)
            ang_left = math.radians(-135.0 + i * 90.0)
            ang_right = math.radians(-45.0 + i * 90.0)
            tip_pt = QPointF(math.cos(ang_tip) * outer_r, math.sin(ang_tip) * outer_r)
            lit_tri = QPolygonF(
                [
                    QPointF(0.0, 0.0),
                    tip_pt,
                    QPointF(math.cos(ang_left) * ir, math.sin(ang_left) * ir),
                ]
            )
            painter.setBrush(_with_alpha(ivory_core, 62))
            painter.drawPolygon(lit_tri)

            shade_tri = QPolygonF(
                [
                    QPointF(0.0, 0.0),
                    tip_pt,
                    QPointF(math.cos(ang_right) * ir, math.sin(ang_right) * ir),
                ]
            )
            painter.setBrush(_with_alpha(deep_shade, 82))
            painter.drawPolygon(shade_tri)

        # Radiant hot white-gold center spark
        core_r = max(1.2, ir * 0.72)
        core_grad = QRadialGradient(QPointF(0.0, 0.0), core_r)
        core_grad.setColorAt(0.0, QColor(255, 255, 255, 255))
        core_grad.setColorAt(0.55, _with_alpha(ivory_core, 220))
        core_grad.setColorAt(1.0, _with_alpha(base, 0))
        painter.setBrush(QBrush(core_grad))
        painter.drawEllipse(QPointF(0.0, 0.0), core_r, core_r)
    finally:
        painter.restore()


# ---------------------------------------------------------------------------
# Glowing teardrop fairy-light bulb
# ---------------------------------------------------------------------------


def draw_fairy_bulb(
    painter: QPainter,
    x: float,
    y: float,
    radius: float,
    color_hex: ColorLike,
    intensity: float = 1.0,
) -> None:
    """Draw a glowing teardrop Christmas fairy bulb with bloom, filament, and socket."""
    if not _is_finite_numbers(x, y, radius, intensity) or radius <= 0.5:
        return

    pwr = _clamp(intensity, 0.0, 2.0)
    bulb_col = _to_qcolor(color_hex, default="#ffd166", alpha=255)
    hot_core = _blend_color(bulb_col, QColor("#ffffff"), 0.84, alpha=255)
    deep_glass = _blend_color(bulb_col, QColor("#12080a"), 0.52, alpha=255)

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.translate(float(x), float(y))

        # Soft multi-stop radial bloom halo
        if pwr > 0.02:
            bloom_r = radius * (2.3 + 1.35 * min(pwr, 1.4))
            bloom = QRadialGradient(QPointF(0.0, radius * 0.15), bloom_r)
            bloom.setColorAt(0.0, _with_alpha(hot_core, _clamp_byte(150 * min(pwr, 1.3))))
            bloom.setColorAt(0.28, _with_alpha(bulb_col, _clamp_byte(110 * min(pwr, 1.3))))
            bloom.setColorAt(0.62, _with_alpha(bulb_col, _clamp_byte(36 * min(pwr, 1.3))))
            bloom.setColorAt(1.0, _with_alpha(bulb_col, 0))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(bloom))
            painter.drawEllipse(QPointF(0.0, radius * 0.15), bloom_r, bloom_r)

        # Teardrop glass bulb path hanging cleanly from neck at y = -radius * 0.88
        neck_y = -radius * 0.88
        tip_y = radius * 1.28
        bulb_path = QPainterPath()
        bulb_path.moveTo(-radius * 0.42, neck_y)
        bulb_path.cubicTo(
            -radius * 1.15,
            -radius * 0.05,
            -radius * 0.95,
            radius * 0.92,
            0.0,
            tip_y,
        )
        bulb_path.cubicTo(
            radius * 0.95,
            radius * 0.92,
            radius * 1.15,
            -radius * 0.05,
            radius * 0.42,
            neck_y,
        )
        bulb_path.closeSubpath()

        # Luminous glass interior fill (distinct unlit glass -> incandescent lit range)
        glass_grad = QRadialGradient(QPointF(-radius * 0.12, -radius * 0.05), radius * 1.55)
        core_mix = _clamp(0.06 + 0.82 * min(pwr, 1.15), 0.06, 0.96)
        body_mix = _clamp(0.22 + 0.78 * min(pwr, 1.05), 0.22, 1.0)
        glass_grad.setColorAt(0.0, _blend_color(deep_glass, _blend_color(bulb_col, QColor("#ffffff"), core_mix, 255), _clamp(0.42 + 0.58 * min(pwr, 1.0), 0.42, 1.0), alpha=255))
        glass_grad.setColorAt(0.45, _blend_color(deep_glass, bulb_col, body_mix, alpha=245))
        glass_grad.setColorAt(0.88, _with_alpha(deep_glass, 238))
        glass_grad.setColorAt(1.0, _with_alpha(deep_glass, 215))

        painter.setBrush(QBrush(glass_grad))
        painter.setPen(_make_pen(_with_alpha(bulb_col, _clamp_byte(75 + 140 * min(pwr, 1.0))), max(0.5, radius * 0.12)))
        painter.drawPath(bulb_path)

        # Bright glowing filament core
        if pwr > 0.08:
            fil_r = radius * (0.34 + 0.16 * min(pwr, 1.2))
            fil_grad = QRadialGradient(QPointF(0.0, radius * 0.05), fil_r * 1.45)
            fil_grad.setColorAt(0.0, QColor(255, 255, 255, _clamp_byte(245 * min(pwr, 1.05))))
            fil_grad.setColorAt(0.55, _with_alpha(hot_core, _clamp_byte(165 * min(pwr, 1.1))))
            fil_grad.setColorAt(1.0, _with_alpha(bulb_col, 0))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(fil_grad))
            painter.drawEllipse(QPointF(0.0, radius * 0.05), fil_r, fil_r * 1.28)

        # Curved glass specular reflection highlight
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(255, 255, 255, _clamp_byte(135 + 75 * min(pwr, 1.0))))
        spec = QPainterPath()
        spec.addEllipse(QRectF(-radius * 0.54, -radius * 0.30, radius * 0.26, radius * 0.54))
        painter.save()
        painter.rotate(-14.0)
        painter.drawPath(spec)
        painter.restore()

        # Subtle brass collar trim on larger bulbs
        if radius >= 7.0:
            collar_w = radius * 0.88
            collar_h = max(1.1, radius * 0.16)
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor("#d4a442"))
            painter.drawRoundedRect(
                QRectF(-collar_w * 0.5, neck_y - collar_h * 0.35, collar_w, collar_h),
                collar_h * 0.4,
                collar_h * 0.4,
            )

        # Tiny dark-green socket cap gripping the top of the bulb
        sock_w = radius * 1.02
        sock_h = max(1.8, radius * 0.62)
        sock_rect = QRectF(-sock_w * 0.5, neck_y - sock_h * 0.78, sock_w, sock_h)
        sock_grad = QLinearGradient(sock_rect.left(), sock_rect.top(), sock_rect.right(), sock_rect.top())
        sock_grad.setColorAt(0.0, QColor("#0a2617"))
        sock_grad.setColorAt(0.38, QColor("#246340"))
        sock_grad.setColorAt(0.72, QColor("#154028"))
        sock_grad.setColorAt(1.0, QColor("#081f12"))
        painter.setBrush(QBrush(sock_grad))
        painter.setPen(_make_pen(QColor("#06170d"), max(0.45, radius * 0.1)))
        painter.drawRoundedRect(sock_rect, sock_h * 0.28, sock_h * 0.28)
    finally:
        painter.restore()


# ---------------------------------------------------------------------------
# Organic scalloped snowdrift cap
# ---------------------------------------------------------------------------


def draw_snow_cap(
    painter: QPainter,
    rect: QRectF | QRect,
    depth: float = 7.0,
    alpha: int = 210,
) -> None:
    """Draw an organic scalloped snowdrift resting along the top edge of `rect`."""
    rf = QRectF(rect).normalized()
    a = _clamp_byte(alpha)
    if (
        not _is_finite_numbers(rf.left(), rf.top(), rf.width(), depth)
        or rf.width() <= 4.0
        or depth <= 0.5
        or a <= 0
    ):
        return

    # Slight horizontal inset so snow tips nestle cleanly inside rounded panel corners
    inset = min(2.5, rf.width() * 0.03) if rf.width() > 14.0 else 0.0
    w = rf.width() - inset * 2.0
    left = rf.left() + inset
    top = rf.top()
    d = float(depth)

    # Deterministic smooth wave parameters keyed gently on width (no frame jitter)
    steps = max(12, min(64, int(w / 10.0)))
    phase = (w * 0.037) % (2.0 * math.pi)
    crest_rise = d * 0.36
    shadow_drop = max(1.4, d * 0.24)

    top_pts: list[QPointF] = []
    bot_pts: list[QPointF] = []
    shadow_bot_pts: list[QPointF] = []

    lobe_freq = max(3.0, min(14.0, w / 32.0))
    for i in range(steps + 1):
        t = i / steps
        x = left + w * t
        # Smooth corner taper so snow hugs rounded panel borders gracefully
        edge = math.sin(math.pi * t) ** 0.60

        # Gentle pillowy top snow mounds
        crest_wave = (
            0.55
            + 0.28 * math.sin(t * math.pi * 3.0 + phase * 0.5)
            + 0.17 * math.cos(t * math.pi * 6.0 - phase)
        )
        y_top = top - crest_rise * edge * crest_wave

        # Organic scalloped hanging snowdrift lobes along bottom contour
        scallop = abs(math.sin(t * math.pi * lobe_freq + phase * 0.35))
        drift_mod = 0.50 + 0.52 * (scallop ** 0.72) + 0.16 * math.sin(t * math.pi * 5.0 + 1.1)
        y_bot = top + d * edge * _clamp(drift_mod, 0.24, 1.22)

        top_pts.append(QPointF(x, y_top))
        bot_pts.append(QPointF(x, y_bot))
        shadow_bot_pts.append(QPointF(x, y_bot + shadow_drop * edge))

    def _build_smooth_snow_path(lower_pts: list[QPointF]) -> QPainterPath:
        path = QPainterPath()
        path.moveTo(top_pts[0])
        for idx in range(1, len(top_pts)):
            prev = top_pts[idx - 1]
            curr = top_pts[idx]
            mid = QPointF((prev.x() + curr.x()) * 0.5, (prev.y() + curr.y()) * 0.5)
            path.quadTo(prev, mid)
        path.lineTo(top_pts[-1])

        # Trace scalloped lower edge right -> left
        path.lineTo(lower_pts[-1])
        for idx in range(len(lower_pts) - 2, -1, -1):
            prev = lower_pts[idx + 1]
            curr = lower_pts[idx]
            mid = QPointF((prev.x() + curr.x()) * 0.5, (prev.y() + curr.y()) * 0.5)
            path.quadTo(prev, mid)
        path.closeSubpath()
        return path

    painter.save()
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)

        # Tapered ice-blue underside shadow (pinches cleanly to zero at corners)
        shadow_path = _build_smooth_snow_path(shadow_bot_pts)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(22, 74, 114, _clamp_byte(a * 0.38)))
        painter.drawPath(shadow_path)

        # Main snow body with sunlit white crest -> glacial ice-blue underside
        snow_path = _build_smooth_snow_path(bot_pts)
        snow_grad = QLinearGradient(left, top - crest_rise, left, top + d * 1.18)
        snow_grad.setColorAt(0.00, QColor(255, 255, 255, a))
        snow_grad.setColorAt(0.42, QColor(242, 250, 255, a))
        snow_grad.setColorAt(0.80, QColor(200, 232, 250, _clamp_byte(a * 0.96)))
        snow_grad.setColorAt(1.00, QColor(162, 210, 238, _clamp_byte(a * 0.90)))
        painter.setBrush(QBrush(snow_grad))
        painter.drawPath(snow_path)

        # Pure snow-white top ridge specular highlight (inset slightly from corner tips)
        if len(top_pts) >= 4:
            ridge_path = QPainterPath()
            ridge_path.moveTo(top_pts[1])
            for idx in range(2, len(top_pts) - 1):
                prev = top_pts[idx - 1]
                curr = top_pts[idx]
                ridge_path.quadTo(prev, QPointF((prev.x() + curr.x()) * 0.5, (prev.y() + curr.y()) * 0.5))
            ridge_path.lineTo(top_pts[-2])
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.setPen(_make_pen(QColor(255, 255, 255, _clamp_byte(min(255, a * 1.10))), max(0.9, d * 0.14)))
            painter.drawPath(ridge_path)

        # Subtle frost glints along wider snow caps
        if w >= 60.0 and d >= 4.0:
            glint_count = min(5, max(2, int(w / 75.0)))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor(255, 255, 255, _clamp_byte(a * 0.88)))
            for g in range(glint_count):
                idx = int(((g + 0.5) / glint_count) * (len(top_pts) - 2)) + 1
                idx = min(len(top_pts) - 2, max(1, idx))
                gx = top_pts[idx].x()
                gy = top_pts[idx].y() * 0.62 + bot_pts[idx].y() * 0.38
                r_g = 1.0 + (0.35 if g % 2 == 0 else 0.0)
                painter.drawEllipse(QPointF(gx, gy), r_g, r_g)
    finally:
        painter.restore()


# ---------------------------------------------------------------------------
# 256x256 Christmas JARVIS snow-globe ornament icon
# ---------------------------------------------------------------------------


def build_christmas_icon_pixmap(size: int = 256) -> QPixmap:
    """Generate a lush Christmas JARVIS snow-globe ornament icon QPixmap."""
    px = max(16, int(round(size))) if math.isfinite(float(size)) else 256
    pixmap = QPixmap(px, px)
    pixmap.fill(Qt.GlobalColor.transparent)

    painter = QPainter(pixmap)
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)

        # Normalize onto a 256x256 artboard so all stroke weights scale seamlessly
        s = px / 256.0
        painter.scale(s, s)

        cx = 128.0
        cy = 142.0
        globe_r = 91.0

        # 1. Soft festive outer crimson-gold aura (kept cleanly inside 256x256 bounds)
        aura_r = globe_r * 1.20
        aura = QRadialGradient(QPointF(cx, cy), aura_r)
        aura.setColorAt(0.0, QColor(255, 198, 92, 62))
        aura.setColorAt(0.68, QColor(214, 40, 57, 46))
        aura.setColorAt(0.88, QColor(214, 40, 57, 14))
        aura.setColorAt(1.0, QColor(214, 40, 57, 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(aura))
        painter.drawEllipse(QPointF(cx, cy), aura_r, aura_r)

        # 2. Ribbed metallic gold bauble crown cap at the top
        draw_ornament_cap(
            painter=painter,
            cx=cx,
            top_y=28.0,
            width=52.0,
            height=25.0,
            gold_color="#ffd166",
            glow=0.88,
        )

        # 3. Spherical snow-globe interior (clipped to bauble circle)
        globe_clip = QPainterPath()
        globe_clip.addEllipse(QPointF(cx, cy), globe_r, globe_r)

        painter.save()
        painter.setClipPath(globe_clip)

        # Deep winter midnight-crimson gradient backdrop
        bg_grad = QRadialGradient(QPointF(cx, cy - 12.0), globe_r * 1.12)
        bg_grad.setColorAt(0.00, QColor("#4d1022"))
        bg_grad.setColorAt(0.42, QColor("#210b1c"))
        bg_grad.setColorAt(0.78, QColor("#0a1324"))
        bg_grad.setColorAt(1.00, QColor("#040811"))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(bg_grad))
        painter.drawEllipse(QPointF(cx, cy), globe_r, globe_r)

        # Radiant crimson-gold JARVIS reactor core glow
        core_glow = QRadialGradient(QPointF(cx, cy), globe_r * 0.72)
        core_glow.setColorAt(0.00, QColor(255, 250, 224, 245))
        core_glow.setColorAt(0.22, QColor(255, 209, 102, 220))
        core_glow.setColorAt(0.50, QColor(230, 57, 70, 155))
        core_glow.setColorAt(0.80, QColor(145, 18, 42, 62))
        core_glow.setColorAt(1.00, QColor(145, 18, 42, 0))
        painter.setBrush(QBrush(core_glow))
        painter.drawEllipse(QPointF(cx, cy), globe_r * 0.72, globe_r * 0.72)

        # Concentric JARVIS HUD tech rings (gold & ruby-ice segments)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        outer_arc_rect = QRectF(cx - 56.0, cy - 56.0, 112.0, 112.0)
        painter.setPen(_make_pen(QColor(255, 209, 102, 165), 2.6))
        for start_deg in (12, 102, 192, 282):
            painter.drawArc(outer_arc_rect, start_deg * 16, 62 * 16)

        mid_arc_rect = QRectF(cx - 40.5, cy - 40.5, 81.0, 81.0)
        painter.setPen(_make_pen(QColor(255, 110, 128, 195), 2.2))
        for start_deg in (30, 150, 270):
            painter.drawArc(mid_arc_rect, start_deg * 16, 86 * 16)

        inner_ring_rect = QRectF(cx - 25.0, cy - 25.0, 50.0, 50.0)
        painter.setPen(_make_pen(QColor(255, 244, 208, 220), 2.0))
        painter.drawEllipse(inner_ring_rect)

        # Snowflake wreath cleanly framed in the winter sky above the snowdrift bed
        wreath_r = 69.0
        sky_angles = (-150.0, -118.0, -62.0, -30.0, 174.0, 6.0)
        for i, ang_deg in enumerate(sky_angles):
            ang = math.radians(ang_deg)
            sx = cx + math.cos(ang) * wreath_r
            sy = cy + math.sin(ang) * wreath_r
            draw_snowflake(
                painter=painter,
                x=sx,
                y=sy,
                radius=10.2 if i % 2 == 0 else 8.2,
                rotation_deg=i * 25.0,
                alpha=220 if i % 2 == 0 else 188,
                color="#e8f8ff" if i % 2 == 0 else "#fff0c2",
                detail=2,
                variant=i % 6,
            )

        # Interior golden stardust & fine snow motes
        motes = (
            (84, 98, 2.2, "#fff3cc"),
            (172, 102, 2.0, "#e8f8ff"),
            (72, 154, 1.8, "#ffd166"),
            (184, 156, 2.1, "#e8f8ff"),
            (94, 180, 1.9, "#fff3cc"),
            (162, 178, 1.7, "#ffd166"),
            (108, 86, 1.6, "#e8f8ff"),
            (150, 88, 1.8, "#ffd166"),
        )
        painter.setPen(Qt.PenStyle.NoPen)
        for mx, my, mr, mcol in motes:
            painter.setBrush(_to_qcolor(mcol, alpha=215))
            painter.drawEllipse(QPointF(mx, my), mr, mr)

        # Sculpted interior snowdrift bed resting cleanly at bottom of snow globe
        bed_path = QPainterPath()
        bed_path.moveTo(cx - globe_r - 4.0, cy + 56.0)
        bed_path.cubicTo(
            cx - 46.0,
            cy + 44.0,
            cx - 10.0,
            cy + 61.0,
            cx + 26.0,
            cy + 49.0,
        )
        bed_path.cubicTo(
            cx + 56.0,
            cy + 39.0,
            cx + 78.0,
            cy + 51.0,
            cx + globe_r + 4.0,
            cy + 58.0,
        )
        bed_path.lineTo(cx + globe_r + 4.0, cy + globe_r + 6.0)
        bed_path.lineTo(cx - globe_r - 4.0, cy + globe_r + 6.0)
        bed_path.closeSubpath()

        bed_grad = QLinearGradient(cx, cy + 43.0, cx, cy + globe_r)
        bed_grad.setColorAt(0.0, QColor(255, 255, 255, 250))
        bed_grad.setColorAt(0.45, QColor(218, 241, 255, 244))
        bed_grad.setColorAt(1.0, QColor(142, 192, 224, 238))
        painter.setBrush(QBrush(bed_grad))
        painter.drawPath(bed_path)

        # Crisp sunlit snow crest highlight along top of interior snowdrift
        crest_path = QPainterPath()
        crest_path.moveTo(cx - globe_r, cy + 56.0)
        crest_path.cubicTo(cx - 46.0, cy + 44.0, cx - 10.0, cy + 61.0, cx + 26.0, cy + 49.0)
        crest_path.cubicTo(cx + 56.0, cy + 39.0, cx + 78.0, cy + 51.0, cx + globe_r, cy + 58.0)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.setPen(_make_pen(QColor(255, 255, 255, 235), 2.2))
        painter.drawPath(crest_path)

        # Central glowing Bethlehem Star / JARVIS winter emblem
        draw_christmas_star(
            painter=painter,
            cx=cx,
            cy=cy,
            outer_r=31.0,
            inner_r=8.2,
            rotation_deg=0.0,
            color="#ffd166",
            glow=1.35,
        )

        # Spherical glass dome specular sheen (upper-left) & warm bounce (lower-right)
        glass_sheen = QRadialGradient(QPointF(cx - 33.0, cy - 36.0), globe_r * 0.92)
        glass_sheen.setColorAt(0.0, QColor(255, 255, 255, 118))
        glass_sheen.setColorAt(0.38, QColor(224, 246, 255, 36))
        glass_sheen.setColorAt(1.0, QColor(255, 255, 255, 0))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QBrush(glass_sheen))
        painter.drawEllipse(QPointF(cx, cy), globe_r, globe_r)

        # Crisp curved glass reflection arc on upper-left shoulder
        painter.setBrush(Qt.BrushStyle.NoBrush)
        arc_r = globe_r - 10.5
        spec_rect = QRectF(cx - arc_r, cy - arc_r, arc_r * 2.0, arc_r * 2.0)
        painter.setPen(_make_pen(QColor(255, 255, 255, 148), 6.0))
        painter.drawArc(spec_rect, 116 * 16, 38 * 16)

        # Subtle crimson-gold bottom inner reflection arc
        painter.setPen(_make_pen(QColor(255, 209, 102, 85), 4.0))
        painter.drawArc(spec_rect, -58 * 16, 36 * 16)

        painter.restore()  # end globe clip

        # 4. Metallic gold bauble bezel rim
        rim_grad = QConicalGradient(QPointF(cx, cy), 45.0)
        rim_grad.setColorAt(0.00, QColor("#fff3c4"))
        rim_grad.setColorAt(0.22, QColor("#d4962a"))
        rim_grad.setColorAt(0.48, QColor("#7a4d0c"))
        rim_grad.setColorAt(0.74, QColor("#ffd166"))
        rim_grad.setColorAt(1.00, QColor("#fff3c4"))
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.setPen(QPen(QBrush(rim_grad), 5.0))
        painter.drawEllipse(QPointF(cx, cy), globe_r, globe_r)

        # Thin dark antique-gold outer keyline so icon pops on both light and dark taskbars
        painter.setPen(_make_pen(QColor(72, 42, 6, 190), 1.5))
        painter.drawEllipse(QPointF(cx, cy), globe_r + 2.5, globe_r + 2.5)

        # 5. Festive holly collar hugging the bauble shoulder without obscuring the gold crown
        draw_holly_cluster(
            painter=painter,
            x=cx,
            y=cy - globe_r + 2.5,
            scale=1.08,
            rotation_deg=180.0,
            alpha=255,
        )

        # 6. Signature Bethlehem star glints on glass highlight & rim
        draw_christmas_star(
            painter=painter,
            cx=74.0,
            cy=86.0,
            outer_r=17.0,
            inner_r=4.2,
            rotation_deg=12.0,
            color="#fff2b2",
            glow=1.1,
        )
        draw_christmas_star(
            painter=painter,
            cx=186.0,
            cy=192.0,
            outer_r=11.0,
            inner_r=2.8,
            rotation_deg=-15.0,
            color="#ffd166",
            glow=0.9,
        )
    finally:
        painter.end()

    return pixmap
