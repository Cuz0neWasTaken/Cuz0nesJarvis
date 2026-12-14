"""
Smooth Animations Engine for JARVIS PyQt6 UI.

Provides frame-rate independent physics primitives (`SpringFloat`, `SmoothValue`)
and buttery-smooth, rapid-toggle-safe PyQt6 animation controllers for floating
drawers, modal overlays, collapsible QSplitter panels, and main window entrances.
"""

from __future__ import annotations

import math
from typing import Callable, Optional, Tuple, Union

from PyQt6.QtCore import (
    QAbstractAnimation,
    QEasingCurve,
    QEvent,
    QObject,
    QParallelAnimationGroup,
    QPoint,
    QPropertyAnimation,
    Qt,
    QVariantAnimation,
)
from PyQt6.QtWidgets import (
    QGraphicsOpacityEffect,
    QSplitter,
    QWidget,
)

try:
    from PyQt6 import sip as _sip
except ImportError:  # pragma: no cover
    _sip = None

__all__ = [
    "SpringFloat",
    "SmoothValue",
    "SlideDrawerAnimator",
    "FadeSlideOverlayAnimator",
    "SplitterSlideAnimator",
    "WindowEntranceChoreographer",
    "animate_window_entrance",
]

_QWIDGETSIZE_MAX = 16_777_215
_PointLike = Union[QPoint, Tuple[int, int]]


def _is_alive(obj: Optional[QObject]) -> bool:
    """Return True if a QObject wrapper still references a live C++ object."""
    if obj is None:
        return False
    if _sip is not None:
        try:
            return not _sip.isdeleted(obj)
        except TypeError:
            pass
    try:
        _ = obj.objectName()
        return True
    except RuntimeError:
        return False


def _to_qpoint(pos: _PointLike) -> QPoint:
    """Normalize a QPoint or (x, y) tuple into a fresh QPoint copy."""
    if isinstance(pos, QPoint):
        return QPoint(pos.x(), pos.y())
    return QPoint(int(pos[0]), int(pos[1]))


def _ensure_opacity_effect(widget: QWidget) -> QGraphicsOpacityEffect:
    """
    Return the widget's existing QGraphicsOpacityEffect or attach a single new one.

    Reusing one effect prevents Qt QPainter state corruption and memory leaks
    under rapid repeated show/hide animations.
    """
    existing = widget.graphicsEffect()
    if isinstance(existing, QGraphicsOpacityEffect) and _is_alive(existing):
        return existing
    effect = QGraphicsOpacityEffect(widget)
    effect.setOpacity(1.0)
    widget.setGraphicsEffect(effect)
    return effect


# ---------------------------------------------------------------------------
# Frame-Rate Independent Physics Primitives
# ---------------------------------------------------------------------------


class SpringFloat:
    """
    Frame-rate independent damped harmonic spring for scalar UI physics.

    Uses semi-implicit Euler integration with automatic sub-stepping whenever
    ``dt > 0.016`` (or tighter for high stiffness) so the simulation stays
    numerically stable even across frame drops or tab switches.
    """

    __slots__ = ("value", "target", "velocity", "stiffness", "damping")

    def __init__(
        self,
        value: float = 0.0,
        target: float = 0.0,
        stiffness: float = 180.0,
        damping: float = 20.0,
    ) -> None:
        self.value: float = float(value)
        self.target: float = float(target)
        self.velocity: float = 0.0
        self.stiffness: float = float(stiffness)
        self.damping: float = float(damping)

    def step(self, dt: float) -> float:
        """Advance spring physics by ``dt`` seconds and return the new value."""
        if not math.isfinite(dt) or dt <= 0.0:
            return self.value

        # Guard against non-finite state poisoning future frames
        if not math.isfinite(self.target):
            return self.value
        if not math.isfinite(self.value) or not math.isfinite(self.velocity):
            self.value = self.target
            self.velocity = 0.0
            return self.value

        # Clamp huge frame stalls (e.g. window drag or system sleep)
        dt = min(float(dt), 0.25)

        stiff = max(0.0, float(self.stiffness)) if math.isfinite(self.stiffness) else 180.0
        damp = max(0.0, float(self.damping)) if math.isfinite(self.damping) else 20.0

        # Guarantee sub-stepping for dt > 0.016, stiff springs, and high damping
        max_h = 0.016
        if stiff > 1.0:
            max_h = min(max_h, 0.5 / math.sqrt(stiff))
        if damp > 1.0:
            max_h = min(max_h, 0.5 / damp)
        max_h = max(max_h, 1e-4)

        steps = max(1, int(math.ceil(dt / max_h)))
        h = dt / steps

        val = self.value
        vel = self.velocity
        tgt = self.target

        for _ in range(steps):
            accel = (tgt - val) * stiff - vel * damp
            vel += accel * h
            val += vel * h

        if abs(tgt - val) < 1e-5 and abs(vel) < 1e-5:
            val = tgt
            vel = 0.0

        self.value = val
        self.velocity = vel
        return val

    def snap(self, val: float) -> float:
        """Immediately jump value and target to ``val`` with zero velocity."""
        v = float(val)
        if not math.isfinite(v):
            return self.value
        self.value = v
        self.target = v
        self.velocity = 0.0
        return v

    def impulse(self, delta_v: float) -> None:
        """Apply an instantaneous velocity kick (useful for reactive pops)."""
        dv = float(delta_v)
        if math.isfinite(dv):
            self.velocity += dv

    def is_settled(self, tol: float = 1e-4) -> bool:
        """Return True when the spring has converged within ``tol``."""
        return abs(self.target - self.value) <= tol and abs(self.velocity) <= tol

    def __repr__(self) -> str:
        return (
            f"SpringFloat(value={self.value:.4f}, target={self.target:.4f}, "
            f"velocity={self.velocity:.4f}, stiffness={self.stiffness}, "
            f"damping={self.damping})"
        )


class SmoothValue:
    """
    Frame-rate independent exponential decay smoother.

    Converges via ``1 - exp(-speed * dt)`` so motion feels identical at
    30 fps, 60 fps, 144 fps, or variable tick rates.
    """

    __slots__ = ("value", "target", "speed")

    def __init__(
        self,
        value: float = 0.0,
        target: float = 0.0,
        speed: float = 10.0,
    ) -> None:
        self.value: float = float(value)
        self.target: float = float(target)
        self.speed: float = float(speed)

    def step(self, dt: float) -> float:
        """Advance exponential smoothing by ``dt`` seconds and return the new value."""
        if not math.isfinite(dt) or dt <= 0.0:
            return self.value

        if not math.isfinite(self.target):
            return self.value
        if not math.isfinite(self.value):
            self.value = self.target
            return self.value

        dt = min(float(dt), 0.5)
        spd = max(0.0, float(self.speed)) if math.isfinite(self.speed) else 10.0
        alpha = 1.0 - math.exp(-spd * dt)
        self.value += (self.target - self.value) * alpha

        if abs(self.target - self.value) < 1e-6:
            self.value = self.target
        return self.value

    def snap(self, val: float) -> float:
        """Immediately set both current value and target to ``val``."""
        v = float(val)
        if not math.isfinite(v):
            return self.value
        self.value = v
        self.target = v
        return v

    def is_settled(self, tol: float = 1e-4) -> bool:
        """Return True when ``value`` is within ``tol`` of ``target``."""
        return abs(self.target - self.value) <= tol

    def __repr__(self) -> str:
        return (
            f"SmoothValue(value={self.value:.4f}, target={self.target:.4f}, "
            f"speed={self.speed})"
        )


# ---------------------------------------------------------------------------
# Floating Drawer Slide + Fade Animator
# ---------------------------------------------------------------------------


class SlideDrawerAnimator(QObject):
    """
    Smooth slide + fade animator for floating overlay drawers (e.g. QuickDrawer,
    ClipboardPanel).

    - Reuses a single ``QGraphicsOpacityEffect`` for the lifetime of the widget.
    - Connects internal completion signals once, avoiding signal accumulation.
    - Reverses smoothly mid-flight under rapid repeated show/hide toggles.
    - Supports dynamic parent resizing via ``update_anchor_pos(pos)``.
    """

    _VALID_DIRECTIONS = ("top", "bottom", "left", "right")

    def __init__(
        self,
        widget: QWidget,
        direction: str = "top",
        duration_ms: int = 260,
        slide_px: int = 26,
    ) -> None:
        super().__init__(widget)
        direction_norm = direction.lower().strip()
        if direction_norm not in self._VALID_DIRECTIONS:
            raise ValueError(
                f"Invalid direction {direction!r}; expected one of {self._VALID_DIRECTIONS}"
            )

        self._widget: QWidget = widget
        self._direction: str = direction_norm
        self._duration_ms: int = max(1, int(duration_ms))
        self._slide_px: int = int(slide_px)

        self._opacity_effect: QGraphicsOpacityEffect = _ensure_opacity_effect(widget)
        if self._opacity_effect.opacity() >= 0.999:
            self._opacity_effect.setEnabled(False)
        self._anchor_pos: Optional[QPoint] = None
        self._state: str = "open" if widget.isVisible() else "closed"
        self._is_open: bool = widget.isVisible()
        self._pending_on_hidden: Optional[Callable[[], None]] = None

        self._pos_anim = QPropertyAnimation(widget, b"pos", self)
        self._opacity_anim = QPropertyAnimation(self._opacity_effect, b"opacity", self)

        self._group = QParallelAnimationGroup(self)
        self._group.addAnimation(self._pos_anim)
        self._group.addAnimation(self._opacity_anim)
        self._group.finished.connect(self._on_finished)

    @property
    def is_open(self) -> bool:
        """True while opening or fully open; False while closing or closed."""
        return self._is_open

    @property
    def is_running(self) -> bool:
        """True if an open or close transition is currently running."""
        return self._group.state() == QAbstractAnimation.State.Running

    def _offset_pos(self, anchor: QPoint) -> QPoint:
        px = self._slide_px
        if self._direction == "top":
            return QPoint(anchor.x(), anchor.y() - px)
        if self._direction == "bottom":
            return QPoint(anchor.x(), anchor.y() + px)
        if self._direction == "left":
            return QPoint(anchor.x() - px, anchor.y())
        return QPoint(anchor.x() + px, anchor.y())

    def _stop_group(self) -> None:
        if self._group.state() != QAbstractAnimation.State.Stopped:
            self._group.stop()

    def _sync_opacity_effect(self) -> QGraphicsOpacityEffect:
        """Ensure our QGraphicsOpacityEffect is alive and still attached."""
        if (
            not _is_alive(self._opacity_effect)
            or self._widget.graphicsEffect() is not self._opacity_effect
        ):
            self._opacity_effect = _ensure_opacity_effect(self._widget)
            self._opacity_anim.setTargetObject(self._opacity_effect)
        return self._opacity_effect

    def show_animated(self, target_pos: Optional[_PointLike] = None) -> None:
        """Slide and fade the drawer into view using ``OutCubic`` easing."""
        if not _is_alive(self._widget):
            return

        self._pending_on_hidden = None
        was_running = self.is_running
        self._stop_group()
        effect = self._sync_opacity_effect()

        if target_pos is not None:
            anchor = _to_qpoint(target_pos)
        elif self._state == "closed" or self._anchor_pos is None:
            anchor = QPoint(self._widget.pos())
        else:
            anchor = QPoint(self._anchor_pos)
        self._anchor_pos = QPoint(anchor)

        hidden_pos = self._offset_pos(anchor)

        if self._state == "closed" or not self._widget.isVisible():
            start_pos = hidden_pos
            start_opacity = 0.0
            self._widget.move(start_pos)
            effect.setOpacity(0.0)
            effect.setEnabled(True)
            self._widget.show()
            self._widget.raise_()
            dur = self._duration_ms
        else:
            start_pos = QPoint(self._widget.pos())
            start_opacity = float(effect.opacity())
            self._widget.show()
            self._widget.raise_()
            if not was_running and start_pos == anchor and start_opacity >= 0.99:
                self._state = "open"
                self._is_open = True
                effect.setOpacity(1.0)
                effect.setEnabled(False)
                return
            effect.setEnabled(True)
            remaining = max(0.2, 1.0 - start_opacity)
            min_dur = min(60, self._duration_ms)
            dur = max(min_dur, int(round(self._duration_ms * remaining)))

        self._pos_anim.setDuration(dur)
        self._pos_anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self._pos_anim.setStartValue(start_pos)
        self._pos_anim.setEndValue(anchor)

        self._opacity_anim.setDuration(dur)
        self._opacity_anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self._opacity_anim.setStartValue(start_opacity)
        self._opacity_anim.setEndValue(1.0)

        self._state = "opening"
        self._is_open = True
        self._group.start()

    def hide_animated(self, on_hidden: Optional[Callable[[], None]] = None) -> None:
        """Slide and fade the drawer out of view using ``InCubic`` easing."""
        if not _is_alive(self._widget):
            if callable(on_hidden):
                on_hidden()
            return

        self._stop_group()
        self._pending_on_hidden = on_hidden
        effect = self._sync_opacity_effect()

        if self._state == "closed" and not self._widget.isVisible():
            self._is_open = False
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            cb = self._pending_on_hidden
            self._pending_on_hidden = None
            if callable(cb):
                cb()
            return

        if self._anchor_pos is None:
            self._anchor_pos = QPoint(self._widget.pos())

        anchor = QPoint(self._anchor_pos)
        hidden_pos = self._offset_pos(anchor)
        start_pos = QPoint(self._widget.pos())
        start_opacity = float(effect.opacity())
        effect.setEnabled(True)

        progress = max(0.2, min(1.0, start_opacity))
        min_dur = min(50, self._duration_ms)
        dur = max(min_dur, int(round(self._duration_ms * progress)))

        self._pos_anim.setDuration(dur)
        self._pos_anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self._pos_anim.setStartValue(start_pos)
        self._pos_anim.setEndValue(hidden_pos)

        self._opacity_anim.setDuration(dur)
        self._opacity_anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self._opacity_anim.setStartValue(start_opacity)
        self._opacity_anim.setEndValue(0.0)

        self._state = "closing"
        self._is_open = False
        self._group.start()

    def toggle(
        self,
        target_pos: Optional[_PointLike] = None,
        on_hidden: Optional[Callable[[], None]] = None,
    ) -> bool:
        """Toggle open/closed state and return the new ``is_open`` value."""
        if self._is_open:
            self.hide_animated(on_hidden=on_hidden)
        else:
            self.show_animated(target_pos=target_pos)
        return self._is_open

    def update_anchor_pos(self, pos: _PointLike) -> None:
        """
        Update the resting position when the parent window resizes.

        Safe to call whether the drawer is open, closed, or mid-animation.
        """
        if not _is_alive(self._widget):
            return

        new_anchor = _to_qpoint(pos)
        self._anchor_pos = QPoint(new_anchor)

        if self._state == "open":
            self._widget.move(new_anchor)
        elif self._state == "closed":
            self._widget.move(new_anchor)
        elif self._state == "opening":
            self._pos_anim.setEndValue(new_anchor)
        elif self._state == "closing":
            self._pos_anim.setEndValue(self._offset_pos(new_anchor))

    def stop(self) -> None:
        """Stop any running animation without firing pending hide callbacks."""
        self._pending_on_hidden = None
        self._stop_group()
        if not _is_alive(self._widget):
            return
        effect = self._sync_opacity_effect()
        if self._state == "opening":
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            self._state = "open"
            self._is_open = True
        elif self._state == "closing":
            self._widget.hide()
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            self._state = "closed"
            self._is_open = False

    def _on_finished(self) -> None:
        if not _is_alive(self._widget):
            self._pending_on_hidden = None
            return

        effect = self._sync_opacity_effect()
        if self._state == "opening":
            self._state = "open"
            self._is_open = True
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
        elif self._state == "closing":
            self._state = "closed"
            self._is_open = False
            self._widget.hide()
            # Restore resting pos and full opacity so direct .show() calls stay visible
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            cb = self._pending_on_hidden
            self._pending_on_hidden = None
            if callable(cb):
                cb()


# ---------------------------------------------------------------------------
# Modal Overlay Fade + Subtle Vertical Slide Animator
# ---------------------------------------------------------------------------


class FadeSlideOverlayAnimator(QObject):
    """
    Smooth modal/floating overlay entrance and exit animator (e.g. CustomizeOverlay,
    RemoteKeyOverlay, SetupOverlay, _CameraPreview).

    Fades opacity while gently sliding vertically by ``offset_y`` pixels.
    """

    def __init__(
        self,
        widget: QWidget,
        duration_ms: int = 240,
        offset_y: int = 18,
    ) -> None:
        super().__init__(widget)
        self._widget: QWidget = widget
        self._duration_ms: int = max(1, int(duration_ms))
        self._offset_y: int = int(offset_y)

        self._opacity_effect: QGraphicsOpacityEffect = _ensure_opacity_effect(widget)
        if self._opacity_effect.opacity() >= 0.999:
            self._opacity_effect.setEnabled(False)
        self._anchor_pos: Optional[QPoint] = None
        self._state: str = "open" if widget.isVisible() else "closed"
        self._is_open: bool = widget.isVisible()
        self._pending_on_done: Optional[Callable[[], None]] = None

        self._pos_anim = QPropertyAnimation(widget, b"pos", self)
        self._opacity_anim = QPropertyAnimation(self._opacity_effect, b"opacity", self)

        self._group = QParallelAnimationGroup(self)
        self._group.addAnimation(self._pos_anim)
        self._group.addAnimation(self._opacity_anim)
        self._group.finished.connect(self._on_finished)

    @property
    def is_open(self) -> bool:
        """True while fading in or visible; False while fading out or hidden."""
        return self._is_open

    @property
    def is_running(self) -> bool:
        """True when an entrance or exit transition is actively running."""
        return self._group.state() == QAbstractAnimation.State.Running

    def _offset_pos(self, anchor: QPoint) -> QPoint:
        return QPoint(anchor.x(), anchor.y() + self._offset_y)

    def _stop_group(self) -> None:
        if self._group.state() != QAbstractAnimation.State.Stopped:
            self._group.stop()

    def _sync_opacity_effect(self) -> QGraphicsOpacityEffect:
        """Ensure our QGraphicsOpacityEffect is alive and still attached."""
        if (
            not _is_alive(self._opacity_effect)
            or self._widget.graphicsEffect() is not self._opacity_effect
        ):
            self._opacity_effect = _ensure_opacity_effect(self._widget)
            self._opacity_anim.setTargetObject(self._opacity_effect)
        return self._opacity_effect

    def fade_in(
        self,
        target_pos: Optional[_PointLike] = None,
        on_done: Optional[Callable[[], None]] = None,
    ) -> None:
        """Fade and gently slide the overlay upward into its resting geometry."""
        if not _is_alive(self._widget):
            if callable(on_done):
                on_done()
            return

        was_running = self.is_running
        self._stop_group()
        self._pending_on_done = on_done
        effect = self._sync_opacity_effect()

        if target_pos is not None:
            anchor = _to_qpoint(target_pos)
        elif self._state == "closed" or self._anchor_pos is None:
            anchor = QPoint(self._widget.pos())
        else:
            anchor = QPoint(self._anchor_pos)
        self._anchor_pos = QPoint(anchor)

        offset_pos = self._offset_pos(anchor)

        if self._state == "closed" or not self._widget.isVisible():
            start_pos = offset_pos
            start_opacity = 0.0
            self._widget.move(start_pos)
            effect.setOpacity(0.0)
            effect.setEnabled(True)
            self._widget.show()
            self._widget.raise_()
            dur = self._duration_ms
        else:
            start_pos = QPoint(self._widget.pos())
            start_opacity = float(effect.opacity())
            self._widget.show()
            self._widget.raise_()
            if not was_running and start_pos == anchor and start_opacity >= 0.99:
                self._state = "open"
                self._is_open = True
                effect.setOpacity(1.0)
                effect.setEnabled(False)
                cb = self._pending_on_done
                self._pending_on_done = None
                if callable(cb):
                    cb()
                return
            effect.setEnabled(True)
            remaining = max(0.2, 1.0 - start_opacity)
            min_dur = min(60, self._duration_ms)
            dur = max(min_dur, int(round(self._duration_ms * remaining)))

        self._pos_anim.setDuration(dur)
        self._pos_anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self._pos_anim.setStartValue(start_pos)
        self._pos_anim.setEndValue(anchor)

        self._opacity_anim.setDuration(dur)
        self._opacity_anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self._opacity_anim.setStartValue(start_opacity)
        self._opacity_anim.setEndValue(1.0)

        self._state = "opening"
        self._is_open = True
        self._group.start()

    def fade_out(self, on_done: Optional[Callable[[], None]] = None) -> None:
        """Fade and gently slide the overlay downward, then hide and invoke ``on_done``."""
        if not _is_alive(self._widget):
            if callable(on_done):
                on_done()
            return

        self._stop_group()
        self._pending_on_done = on_done
        effect = self._sync_opacity_effect()

        if self._state == "closed" and not self._widget.isVisible():
            self._is_open = False
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            cb = self._pending_on_done
            self._pending_on_done = None
            if callable(cb):
                cb()
            return

        if self._anchor_pos is None:
            self._anchor_pos = QPoint(self._widget.pos())

        anchor = QPoint(self._anchor_pos)
        exit_pos = self._offset_pos(anchor)
        start_pos = QPoint(self._widget.pos())
        start_opacity = float(effect.opacity())
        effect.setEnabled(True)

        progress = max(0.2, min(1.0, start_opacity))
        min_dur = min(50, self._duration_ms)
        dur = max(min_dur, int(round(self._duration_ms * progress)))

        self._pos_anim.setDuration(dur)
        self._pos_anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self._pos_anim.setStartValue(start_pos)
        self._pos_anim.setEndValue(exit_pos)

        self._opacity_anim.setDuration(dur)
        self._opacity_anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self._opacity_anim.setStartValue(start_opacity)
        self._opacity_anim.setEndValue(0.0)

        self._state = "closing"
        self._is_open = False
        self._group.start()

    def update_anchor_pos(self, pos: _PointLike) -> None:
        """Update resting position when the parent window resizes."""
        if not _is_alive(self._widget):
            return

        new_anchor = _to_qpoint(pos)
        self._anchor_pos = QPoint(new_anchor)

        if self._state in ("open", "closed"):
            self._widget.move(new_anchor)
        elif self._state == "opening":
            self._pos_anim.setEndValue(new_anchor)
        elif self._state == "closing":
            self._pos_anim.setEndValue(self._offset_pos(new_anchor))

    def stop(self) -> None:
        """Cancel any active animation without triggering completion callbacks."""
        self._pending_on_done = None
        self._stop_group()
        if not _is_alive(self._widget):
            return
        effect = self._sync_opacity_effect()
        if self._state == "opening":
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            self._state = "open"
            self._is_open = True
        elif self._state == "closing":
            self._widget.hide()
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            self._state = "closed"
            self._is_open = False

    def _on_finished(self) -> None:
        cb = self._pending_on_done
        self._pending_on_done = None

        if not _is_alive(self._widget):
            return

        effect = self._sync_opacity_effect()
        if self._state == "opening":
            self._state = "open"
            self._is_open = True
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            if callable(cb):
                cb()
        elif self._state == "closing":
            self._state = "closed"
            self._is_open = False
            self._widget.hide()
            if self._anchor_pos is not None:
                self._widget.move(self._anchor_pos)
            effect.setOpacity(1.0)
            effect.setEnabled(False)
            if callable(cb):
                cb()


# ---------------------------------------------------------------------------
# Collapsible QSplitter Child Panel Slide Animator
# ---------------------------------------------------------------------------


class SplitterSlideAnimator(QObject):
    """
    Smoothly slides a ``QSplitter`` child panel (such as ``_content_panel``)
    between size 0 and ``target_height`` using ``QVariantAnimation``.

    Temporarily relaxes the panel's min/max constraints during the transition
    so inner child minimum sizes do not cause a jarring snap, then restores
    the original constraints on completion so splitter handle dragging stays
    completely unlocked.
    """

    def __init__(
        self,
        splitter: QSplitter,
        panel: QWidget,
        target_height: int = 220,
        duration_ms: int = 280,
    ) -> None:
        super().__init__(splitter)
        self._splitter: QSplitter = splitter
        self._panel: QWidget = panel
        self._target_height: int = max(40, int(target_height))
        self._duration_ms: int = max(1, int(duration_ms))

        self._saved_min: Optional[int] = None
        self._saved_max: Optional[int] = None
        self._active_target: int = self._target_height
        self._last_applied_size: Optional[int] = None
        self._state: str = "open" if panel.isVisible() else "closed"
        self._is_open: bool = panel.isVisible()
        self._pending_on_done: Optional[Callable[[], None]] = None

        self._anim = QVariantAnimation(self)
        self._anim.valueChanged.connect(self._on_value_changed)
        self._anim.finished.connect(self._on_finished)

    @property
    def is_open(self) -> bool:
        """True while sliding open or open; False while sliding closed or closed."""
        return self._is_open

    @property
    def is_running(self) -> bool:
        """True while the splitter slide animation is actively running."""
        return self._anim.state() == QAbstractAnimation.State.Running

    def _is_vertical(self) -> bool:
        return self._splitter.orientation() == Qt.Orientation.Vertical

    def _capture_constraints_once(self) -> None:
        if self._saved_min is not None:
            return
        if self._is_vertical():
            self._saved_min = self._panel.minimumHeight()
            self._saved_max = self._panel.maximumHeight()
        else:
            self._saved_min = self._panel.minimumWidth()
            self._saved_max = self._panel.maximumWidth()

    def _set_panel_limits(self, min_val: int, max_val: int) -> None:
        min_clamped = max(0, int(min_val))
        max_clamped = max(min_clamped, min(_QWIDGETSIZE_MAX, int(max_val)))
        if self._is_vertical():
            self._panel.setMinimumHeight(min_clamped)
            self._panel.setMaximumHeight(max_clamped)
        else:
            self._panel.setMinimumWidth(min_clamped)
            self._panel.setMaximumWidth(max_clamped)

    def _restore_constraints(self) -> None:
        if self._saved_min is None or not _is_alive(self._panel):
            return
        max_val = self._saved_max if self._saved_max is not None else _QWIDGETSIZE_MAX
        self._set_panel_limits(self._saved_min, max_val)

    def _splitter_total_size(self) -> int:
        sizes = self._splitter.sizes()
        total = sum(sizes)
        if total > 0:
            return total
        return (
            self._splitter.height()
            if self._is_vertical()
            else self._splitter.width()
        )

    def _current_panel_size(self) -> int:
        idx = self._splitter.indexOf(self._panel)
        sizes = self._splitter.sizes()
        if 0 <= idx < len(sizes) and sizes[idx] > 0:
            return sizes[idx]
        if not self._panel.isVisible():
            return 0
        return self._panel.height() if self._is_vertical() else self._panel.width()

    def _apply_panel_size(self, size: int) -> None:
        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            return
        idx = self._splitter.indexOf(self._panel)
        sizes = self._splitter.sizes()
        if idx < 0 or not sizes:
            return

        total = sum(sizes)
        if total <= 0:
            total = self._splitter_total_size()
        if total <= 0:
            return

        panel_sz = max(0, min(int(size), total))
        rem = max(0, total - panel_sz)

        other_indices = [
            i for i in range(len(sizes))
            if i != idx and self._splitter.widget(i) is not None
            and self._splitter.widget(i).isVisible()
        ]
        if not other_indices:
            other_indices = [i for i in range(len(sizes)) if i != idx]

        new_sizes = list(sizes)
        new_sizes[idx] = panel_sz

        if other_indices:
            other_sum = sum(sizes[i] for i in other_indices)
            if other_sum > 0:
                distributed = 0
                for pos_i, i in enumerate(other_indices):
                    if pos_i == len(other_indices) - 1:
                        new_sizes[i] = max(0, rem - distributed)
                    else:
                        share = int(round(rem * (sizes[i] / other_sum)))
                        new_sizes[i] = share
                        distributed += share
            else:
                base = rem // len(other_indices)
                extra = rem - base * len(other_indices)
                for pos_i, i in enumerate(other_indices):
                    new_sizes[i] = base + (extra if pos_i == 0 else 0)

        self._splitter.setSizes(new_sizes)

    def _stop_anim(self) -> None:
        if self._anim.state() != QAbstractAnimation.State.Stopped:
            self._anim.stop()

    def _ensure_panel_collapsible(self) -> None:
        """Allow only this animator's panel to collapse without altering siblings."""
        idx = self._splitter.indexOf(self._panel)
        if idx >= 0:
            self._splitter.setCollapsible(idx, True)

    def open_panel(
        self,
        target_height: Optional[int] = None,
        on_done: Optional[Callable[[], None]] = None,
    ) -> None:
        """Slide the splitter panel smoothly open to ``target_height`` (``OutCubic``)."""
        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            if callable(on_done):
                on_done()
            return

        self._stop_anim()
        self._last_applied_size = None
        self._pending_on_done = on_done
        self._capture_constraints_once()
        self._ensure_panel_collapsible()

        desired = max(40, int(target_height if target_height is not None else self._target_height))
        total = self._splitter_total_size()
        if total > 160:
            effective = min(desired, max(total - 120, 60))
        elif total > 0:
            effective = min(desired, total)
        else:
            effective = desired
        self._active_target = effective

        if not self._panel.isVisible() or self._state == "closed":
            start_h = 0
            self._set_panel_limits(0, 0)
            self._panel.show()
            self._apply_panel_size(0)
            self._last_applied_size = 0
            dur = self._duration_ms
        else:
            start_h = self._current_panel_size()
            if start_h == effective and self._state == "open":
                self._restore_constraints()
                self._is_open = True
                cb = self._pending_on_done
                self._pending_on_done = None
                if callable(cb):
                    cb()
                return
            self._set_panel_limits(0, start_h)
            self._last_applied_size = start_h
            frac = abs(effective - start_h) / max(effective, 1)
            min_dur = min(60, self._duration_ms)
            dur = max(min_dur, int(round(self._duration_ms * min(1.0, max(0.25, frac)))))

        self._anim.setDuration(dur)
        self._anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self._anim.setStartValue(float(start_h))
        self._anim.setEndValue(float(effective))

        self._state = "opening"
        self._is_open = True
        self._anim.start()

    def close_panel(self, on_done: Optional[Callable[[], None]] = None) -> None:
        """Slide the splitter panel smoothly down to 0 (``InCubic``) and hide it."""
        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            if callable(on_done):
                on_done()
            return

        self._stop_anim()
        self._last_applied_size = None
        self._pending_on_done = on_done
        self._capture_constraints_once()
        self._ensure_panel_collapsible()

        if not self._panel.isVisible() and self._state == "closed":
            self._restore_constraints()
            self._is_open = False
            cb = self._pending_on_done
            self._pending_on_done = None
            if callable(cb):
                cb()
            return

        start_h = self._current_panel_size()
        if start_h <= 0:
            self._panel.hide()
            self._restore_constraints()
            self._state = "closed"
            self._is_open = False
            cb = self._pending_on_done
            self._pending_on_done = None
            if callable(cb):
                cb()
            return

        self._set_panel_limits(0, start_h)
        self._last_applied_size = start_h
        frac = min(1.0, max(0.2, start_h / max(self._target_height, 1)))
        min_dur = min(50, self._duration_ms)
        dur = max(min_dur, int(round(self._duration_ms * frac)))

        self._anim.setDuration(dur)
        self._anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self._anim.setStartValue(float(start_h))
        self._anim.setEndValue(0.0)

        self._state = "closing"
        self._is_open = False
        self._anim.start()

    def toggle(
        self,
        target_height: Optional[int] = None,
        on_done: Optional[Callable[[], None]] = None,
    ) -> bool:
        """Toggle the splitter panel open or closed and return new ``is_open``."""
        if self._is_open:
            self.close_panel(on_done=on_done)
        else:
            self.open_panel(target_height=target_height, on_done=on_done)
        return self._is_open

    def stop(self) -> None:
        """Stop animation immediately and restore unlocked splitter constraints."""
        self._pending_on_done = None
        self._last_applied_size = None
        self._stop_anim()
        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            return
        self._restore_constraints()
        if self._state == "opening":
            self._apply_panel_size(self._active_target)
            self._state = "open"
            self._is_open = True
        elif self._state == "closing":
            self._panel.hide()
            self._apply_panel_size(0)
            self._state = "closed"
            self._is_open = False

    def _on_value_changed(self, value: object) -> None:
        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            return
        h = max(0, int(round(float(value))))
        if h == self._last_applied_size:
            return
        self._last_applied_size = h
        self._set_panel_limits(0, h)
        self._apply_panel_size(h)

    def _on_finished(self) -> None:
        cb = self._pending_on_done
        self._pending_on_done = None
        self._last_applied_size = None

        if not (_is_alive(self._splitter) and _is_alive(self._panel)):
            return

        if self._state == "opening":
            self._state = "open"
            self._is_open = True
            self._restore_constraints()
            self._apply_panel_size(self._active_target)
            if callable(cb):
                cb()
        elif self._state == "closing":
            self._state = "closed"
            self._is_open = False
            self._panel.hide()
            self._restore_constraints()
            self._apply_panel_size(0)
            if callable(cb):
                cb()


# ---------------------------------------------------------------------------
# Main Window Entrance Choreography
# ---------------------------------------------------------------------------


def animate_window_entrance(
    window: QWidget,
    duration_ms: int = 340,
    on_done: Optional[Callable[[], None]] = None,
) -> Optional[QPropertyAnimation]:
    """
    Smooth subtle fade-in for a top-level window (``windowOpacity`` 0.0 -> 1.0
    with ``OutCubic`` easing).

    Safe on Windows, macOS, Linux, and headless ``offscreen`` Qt platforms.
    Guarantees the window ends at opacity 1.0 even if interrupted or unsupported.
    """
    if not _is_alive(window):
        if callable(on_done):
            on_done()
        return None

    # Stop any previous entrance animation attached to this window
    prev = getattr(window, "_jarvis_entrance_anim", None)
    was_running = False
    if isinstance(prev, QPropertyAnimation) and _is_alive(prev):
        was_running = prev.state() == QAbstractAnimation.State.Running
        if prev.state() != QAbstractAnimation.State.Stopped:
            prev.stop()
        prev.deleteLater()

    try:
        if was_running:
            start_opacity = max(0.0, min(1.0, float(window.windowOpacity())))
        else:
            start_opacity = 0.0
            window.setWindowOpacity(0.0)

        dur = max(1, int(duration_ms))
        if was_running:
            remaining = max(0.2, 1.0 - start_opacity)
            dur = max(min(60, dur), int(round(dur * remaining)))

        anim = QPropertyAnimation(window, b"windowOpacity", window)
        anim.setDuration(dur)
        anim.setStartValue(start_opacity)
        anim.setEndValue(1.0)
        anim.setEasingCurve(QEasingCurve.Type.OutCubic)

        def _finish() -> None:
            if _is_alive(window):
                try:
                    window.setWindowOpacity(1.0)
                except Exception:
                    pass
                if getattr(window, "_jarvis_entrance_anim", None) is anim:
                    try:
                        delattr(window, "_jarvis_entrance_anim")
                    except AttributeError:
                        pass
            if _is_alive(anim):
                anim.deleteLater()
            if callable(on_done):
                on_done()

        anim.finished.connect(_finish)
        setattr(window, "_jarvis_entrance_anim", anim)
        anim.start()
        return anim
    except Exception:
        try:
            window.setWindowOpacity(1.0)
        except Exception:
            pass
        if callable(on_done):
            on_done()
        return None


class WindowEntranceChoreographer(QObject):
    """
    Coordinates a subtle window entrance fade-in when a main window is shown.

    Can be invoked directly via ``WindowEntranceChoreographer.animate_window_entrance(...)``
    or instantiated and attached to a window's first ``Show`` event via
    ``attach_to_first_show()``.
    """

    def __init__(
        self,
        window: Optional[QWidget] = None,
        duration_ms: int = 340,
    ) -> None:
        super().__init__(window)
        self._window: Optional[QWidget] = window
        self._duration_ms: int = max(1, int(duration_ms))
        self._anim: Optional[QPropertyAnimation] = None
        self._attached: bool = False
        self._played: bool = False
        self._pending_on_done: Optional[Callable[[], None]] = None

    @staticmethod
    def animate_window_entrance(
        window: QWidget,
        duration_ms: int = 340,
        on_done: Optional[Callable[[], None]] = None,
    ) -> Optional[QPropertyAnimation]:
        """Run a smooth ``OutCubic`` fade-in on ``window``."""
        return animate_window_entrance(window, duration_ms=duration_ms, on_done=on_done)

    def play(
        self,
        window: Optional[QWidget] = None,
        duration_ms: Optional[int] = None,
        on_done: Optional[Callable[[], None]] = None,
    ) -> Optional[QPropertyAnimation]:
        """Immediately start the window entrance fade-in animation."""
        target = window if window is not None else self._window
        if target is None:
            return None
        self._window = target
        dur = self._duration_ms if duration_ms is None else max(1, int(duration_ms))
        self._played = True
        self._anim = animate_window_entrance(target, duration_ms=dur, on_done=on_done)
        return self._anim

    def attach_to_first_show(
        self,
        window: Optional[QWidget] = None,
        on_done: Optional[Callable[[], None]] = None,
    ) -> None:
        """Install an event filter so the entrance plays once on first ``Show``."""
        target = window if window is not None else self._window
        if target is None or not _is_alive(target):
            return
        if self._attached and self._window is not None and self._window is not target:
            if _is_alive(self._window):
                self._window.removeEventFilter(self)
            self._attached = False
        self._window = target
        self._pending_on_done = on_done
        self._played = False
        if not self._attached:
            target.installEventFilter(self)
            self._attached = True

    def stop(self) -> None:
        """Stop any active entrance animation and ensure full window opacity."""
        self._pending_on_done = None
        if self._anim is not None and _is_alive(self._anim):
            if self._anim.state() != QAbstractAnimation.State.Stopped:
                self._anim.stop()
            self._anim.deleteLater()
            self._anim = None
        if self._window is not None and _is_alive(self._window):
            try:
                self._window.setWindowOpacity(1.0)
            except Exception:
                pass

    def eventFilter(self, watched: QObject, event: QEvent) -> bool:
        if (
            watched is self._window
            and not self._played
            and event.type() == QEvent.Type.Show
        ):
            self._played = True
            if self._attached and _is_alive(self._window):
                self._window.removeEventFilter(self)
                self._attached = False
            cb = self._pending_on_done
            self._pending_on_done = None
            self.play(on_done=cb)
        return super().eventFilter(watched, event)
