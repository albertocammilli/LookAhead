"""Animazioni dell'interfaccia: durate e curve comuni, stato dei pulsanti (passaggio del mouse
e onda del clic), indicatore che scorre sotto i controlli a scelta singola, pagine che entrano,
finestre che compaiono.

Regola del timer: tra la pressione della barra e la fine della solve nessuna animazione deve
occupare il thread dell'interfaccia. `set_busy(True)` porta subito alla fine quelle in corso
(con il loro valore finale) e fa saltare le nuove; il filtro dei pulsanti si toglie finché dura.
Con le animazioni spente si applica sempre e subito lo stato finale."""

from __future__ import annotations

import math
import os

from PyQt6 import sip
from PyQt6.QtCore import (QAbstractAnimation, QEasingCurve, QEvent, QObject, QPoint, QPointF, QRectF,
                          QSequentialAnimationGroup, Qt, QVariantAnimation)
from PyQt6.QtGui import QColor, QLinearGradient, QPainter, QPainterPath, QPen
from PyQt6.QtWidgets import (QAbstractButton, QApplication, QCheckBox, QDialog, QGraphicsOpacityEffect, QLineEdit,
                             QRadioButton, QWidget)

# durate di base (ms), moltiplicate dalla velocità scelta nelle impostazioni
FAST = 150
NORMAL = 260
SLOW = 460
OUT = QEasingCurve.Type.OutCubic
IN_OUT = QEasingCurve.Type.InOutCubic
POP = QEasingCurve.Type.OutBack

HOVER_ALPHA = 0.08          # velo del colore del testo sui pulsanti sotto il mouse
RIPPLE_ALPHA = 0.18         # onda del clic

# stato comune: impostazioni, solve in corso, colori per i disegni
_enabled = os.environ.get("CSTIMERPRO_ANIMATIONS", "1") != "0"
_speed = 1.0
_busy = False
_running: set = set()
_filter = None
STYLE = {"text": QColor("#e8eaf0"), "accent": QColor("#5b7cff"), "accent2": QColor("#9b4dff"),
         "border": QColor(91, 124, 255, 150), "radius": 10.0}


def configure(enabled: bool, speed_pct: int, colors: dict | None = None, corner_radius: int | None = None):
    """Impostazioni delle animazioni e colori per stato dei pulsanti e indicatori."""
    global _enabled, _speed
    _enabled = bool(enabled) and os.environ.get("CSTIMERPRO_ANIMATIONS", "1") != "0"
    _speed = max(0.3, min(3.0, speed_pct / 100.0))
    if colors is not None:
        STYLE["text"] = QColor(colors["text"])
        STYLE["accent"] = QColor(colors["accent"])
        STYLE["accent2"] = QColor(colors.get("accent2", colors["accent"]))
        border = QColor(colors["accent"])
        border.setAlphaF(0.6)
        STYLE["border"] = border
    if corner_radius is not None:
        STYLE["radius"] = float(max(4, int(corner_radius) - 6))      # come i controlli piccoli del QSS
    app = QApplication.instance()
    if app is not None:
        # menu, tendine e tooltip: le animazioni di Qt
        for effect in (Qt.UIEffect.UI_General, Qt.UIEffect.UI_AnimateMenu, Qt.UIEffect.UI_FadeMenu,
                       Qt.UIEffect.UI_AnimateCombo, Qt.UIEffect.UI_AnimateTooltip, Qt.UIEffect.UI_FadeTooltip):
            QApplication.setEffectEnabled(effect, _enabled)


def enabled() -> bool:
    return _enabled


def active() -> bool:
    """Si può animare adesso: animazioni accese e nessuna solve in corso."""
    return _enabled and not _busy


def set_busy(on: bool):
    """Solve in corso (o barra tenuta premuta): tutto alla fine e niente filtro dei pulsanti."""
    global _busy
    on = bool(on)
    if on == _busy:
        return
    _busy = on
    if on:
        finish_all()
    app = QApplication.instance()
    if _filter is not None and app is not None:
        if on:
            app.removeEventFilter(_filter)
        else:
            app.installEventFilter(_filter)


def finish_all():
    for anim in list(_running):
        _finish(anim)


def _finish(anim):
    _running.discard(anim)
    try:
        if sip.isdeleted(anim):
            return
        if anim.state() != QAbstractAnimation.State.Stopped:
            # alla fine: valore finale e `finished` (la pulizia di chi l'ha avviata)
            anim.setCurrentTime(anim.totalDuration())
    except RuntimeError:
        pass


def stop(owner: QObject, key: str = ""):
    """Porta alla fine l'animazione `key` di `owner`, se c'è."""
    anims = getattr(owner, "_motion_anims", None)
    if anims and key in anims:
        _finish(anims.pop(key))


def running(owner: QObject, key: str = "") -> bool:
    anims = getattr(owner, "_motion_anims", None)
    anim = anims.get(key) if anims else None
    try:
        return anim is not None and not sip.isdeleted(anim) and anim.state() == QAbstractAnimation.State.Running
    except RuntimeError:
        return False


def duration(ms: int) -> int:
    return max(1, int(ms * _speed))


def tween(owner: QObject, ms: int, step, done=None, key: str = "", curve=OUT, delay: int = 0,
          start: float = 0.0, end: float = 1.0):
    """Anima un numero da `start` a `end` chiamando `step(valore)`; `done()` alla fine.
    Un'animazione con la stessa chiave sullo stesso oggetto viene prima portata alla fine.
    Con le animazioni spente (o durante la solve) si applica subito il valore finale."""
    stop(owner, key)
    if not active() or ms <= 0:
        step(end)
        if done is not None:
            done()
        return None
    anim = QVariantAnimation(owner)
    anim.setStartValue(float(start))
    anim.setEndValue(float(end))
    anim.setDuration(duration(ms))
    anim.setEasingCurve(QEasingCurve(curve))
    root = anim
    if delay > 0:
        root = QSequentialAnimationGroup(owner)
        root.addPause(duration(delay))
        root.addAnimation(anim)

    def safe_step(value):
        try:
            step(float(value))
        except RuntimeError:             # oggetto già distrutto: l'animazione non serve più
            root.stop()

    def finished():
        _running.discard(root)
        anims = getattr(owner, "_motion_anims", None)
        if anims is not None and anims.get(key) is root:
            del anims[key]
        if done is not None:
            try:
                done()
            except RuntimeError:
                pass

    anim.valueChanged.connect(safe_step)
    root.finished.connect(finished)
    # niente `destroyed` collegato a Python (durante la garbage collection fa cadere PyQt): le
    # animazioni morte con il loro oggetto si tolgono qui
    for dead in [a for a in _running if sip.isdeleted(a)]:
        _running.discard(dead)
    if getattr(owner, "_motion_anims", None) is None:
        owner._motion_anims = {}
    owner._motion_anims[key] = root
    _running.add(root)
    step(float(start))
    root.start(QAbstractAnimation.DeletionPolicy.DeleteWhenStopped)
    return root


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def lerp_rect(a: QRectF, b: QRectF, t: float) -> QRectF:
    return QRectF(lerp(a.x(), b.x(), t), lerp(a.y(), b.y(), t), lerp(a.width(), b.width(), t),
                  lerp(a.height(), b.height(), t))


# ================================================================================ widget che entrano
def _ancestor_effect(widget: QWidget) -> bool:
    w = widget.parentWidget()
    while w is not None:
        if w.graphicsEffect() is not None:
            return True
        w = w.parentWidget()
    return False


def _opacity_effect(widget: QWidget):
    """Effetto di opacità del widget: il nostro se c'è già, uno nuovo se si può (niente
    effetti annidati: il widget dentro un altro che sta già sfumando si sposta e basta)."""
    effect = widget.graphicsEffect()
    if effect is not None:
        return effect if getattr(effect, "_motion", False) else None
    if _ancestor_effect(widget):
        return None
    effect = QGraphicsOpacityEffect(widget)
    effect._motion = True
    effect.setOpacity(1.0)
    widget.setGraphicsEffect(effect)
    return effect


def _drop_effect(widget: QWidget, effect):
    try:
        if effect is not None and widget.graphicsEffect() is effect:
            widget.setGraphicsEffect(None)
    except RuntimeError:
        pass


def _slide(widget: QWidget, dy: float):
    """Spostamento verticale che rispetta il layout: se nel frattempo lo sposta lui, quella
    diventa la nuova posizione di arrivo."""
    state = {"base": widget.pos(), "placed": None}

    def move(offset: float):
        cur = widget.pos()
        if state["placed"] is not None and cur != state["placed"]:
            state["base"] = cur
        pos = QPoint(state["base"].x(), state["base"].y() + round(offset))
        state["placed"] = pos
        if pos != cur:
            widget.move(pos)
    return move


def enter(widget: QWidget, dy: float = 10, ms: int = NORMAL, delay: int = 0, curve=OUT, done=None):
    """Il widget compare sfumando e salendo di `dy` pixel (negativo: scende)."""
    if widget is None or not active():
        if done is not None:
            done()
        return
    stop(widget, "presence")            # prima: l'animazione precedente toglie il suo effetto
    effect = _opacity_effect(widget)
    move = _slide(widget, dy) if dy else None

    def step(t):
        if effect is not None:
            effect.setOpacity(max(0.0, min(1.0, t)))
        if move is not None:
            move(dy * (1.0 - t))

    def end():
        _drop_effect(widget, effect)
        if done is not None:
            done()
    tween(widget, ms, step, end, key="presence", curve=curve, delay=delay)


def leave(widget: QWidget, dy: float = 6, ms: int = FAST + 40, done=None):
    """Il widget sparisce sfumando (e scendendo di `dy`), poi `done` (di solito `hide`)."""
    finish = done or widget.hide
    stop(widget, "presence")
    if not widget.isVisible() or not active():
        finish()
        return
    effect = _opacity_effect(widget)
    move = _slide(widget, dy) if dy else None
    base = widget.pos()

    def step(t):
        if effect is not None:
            effect.setOpacity(max(0.0, 1.0 - t))
        if move is not None:
            move(dy * t)

    def end():
        _drop_effect(widget, effect)
        if move is not None:
            widget.move(base)
        finish()
    tween(widget, ms, step, end, key="presence", curve=QEasingCurve.Type.InCubic)


def fade_window(win: QWidget, ms: int = NORMAL, done=None):
    """Finestra di primo livello che compare sfumando, dall'opacità che ha adesso (di solito 0)."""
    tween(win, ms, win.setWindowOpacity, done, key="window", start=max(0.0, min(1.0, win.windowOpacity())))


def switch_page(page: QWidget, dy: float = 12, ms: int = NORMAL):
    """Pagina appena mostrata in una pila (schede, impostazioni, profilo, vista grande)."""
    if page is not None and page.isVisible():
        enter(page, dy=dy, ms=ms)


# ================================================================================ cambi di vista
class _Snapshot(QWidget):
    """Immagine della vista di prima, sopra a quella nuova: sfuma e si allontana appena."""

    def __init__(self, host: QWidget, pixmap):
        super().__init__(host)
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self.pixmap = pixmap
        self.t = 0.0
        self.setGeometry(host.rect())

    def paintEvent(self, _):
        if self.t >= 1.0:
            return
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
        p.setOpacity(1.0 - self.t)
        k = 1.0 + 0.025 * self.t                    # si allarga di poco mentre sparisce
        w, h = self.width(), self.height()
        p.translate(w / 2, h / 2)
        p.scale(k, k)
        p.translate(-w / 2, -h / 2)
        p.drawPixmap(QRectF(0, 0, w, h), self.pixmap, QRectF(self.pixmap.rect()))
        p.end()


def morph(host: QWidget, change, enter_widgets=None, ms: int = SLOW):
    """Cambio di vista senza scatti: si fotografa `host`, si applica `change()` e la foto sfuma
    sopra alla disposizione nuova, mentre i widget di `enter_widgets()` (le colonne) salgono al
    loro posto uno dopo l'altro. Annidato in un altro cambio, esegue solo `change`."""
    if getattr(host, "_morphing", False) or not active() or not host.isVisible() \
            or host.width() < 2 or host.height() < 2:
        change()
        return
    pixmap = host.grab()
    snap = _Snapshot(host, pixmap)
    snap.show()
    snap.raise_()
    host._morphing = True
    try:
        change()
    finally:
        host._morphing = False
    snap.setGeometry(host.rect())
    snap.raise_()
    for i, w in enumerate(enter_widgets() if enter_widgets else []):
        if w.isVisible():
            enter(w, dy=14, ms=ms, delay=60 * i)

    def step(t):
        snap.t = t
        snap.update()

    def done():
        snap.hide()
        snap.deleteLater()
    tween(snap, ms, step, done, key="morph", curve=OUT)


# ================================================================================ indicatore che scorre
class SlidingIndicator:
    """Pillola accesa di un gruppo di pulsanti esclusivi (controllo segmentato, navigazione):
    la disegna il contenitore sotto ai pulsanti e scorre da una voce all'altra. I pulsanti
    accesi non hanno sfondo nel QSS."""

    def __init__(self, host: QWidget, group):
        self.host = host
        self.group = group
        self._button = group.checkedButton()        # voce accesa (quella da cui si parte)
        self._from: QRectF | None = None
        self._t = 1.0
        group.buttonToggled.connect(self._toggled)

    def _rect(self, b) -> QRectF | None:
        if b is None or b.isHidden() or b.parentWidget() is None:
            return None
        top_left = b.mapTo(self.host, QPoint(0, 0))
        return QRectF(top_left.x(), top_left.y(), b.width(), b.height())

    def current(self) -> QRectF | None:
        target = self._rect(self.group.checkedButton())
        if target is None or self._from is None or self._t >= 1.0:
            return target
        return lerp_rect(self._from, target, self._t)

    def _toggled(self, button, on: bool):
        if not on:
            self.host.update()
            return
        previous, self._button = self._button, button
        start = self._rect(previous) if previous is not button else None
        if start is not None and self._from is not None and self._t < 1.0:
            start = lerp_rect(self._from, start, self._t)        # era ancora in viaggio
        if start is None or not self.host.isVisible() or not active():
            stop(self.host, "indicator")
            self._from, self._t = None, 1.0
            self.host.update()
            return
        stop(self.host, "indicator")
        self._from = start

        def step(t):
            self._t = t
            self.host.update()
        tween(self.host, NORMAL, step, key="indicator", curve=IN_OUT)

    def paint(self, p: QPainter):
        r = self.current()
        if r is None or r.width() <= 0:
            return
        r = r.adjusted(0.5, 0.5, -0.5, -0.5)
        radius = min(STYLE["radius"], r.height() / 2)
        g = QLinearGradient(r.topLeft(), r.bottomRight())
        g.setColorAt(0.0, STYLE["accent"])
        g.setColorAt(1.0, STYLE["accent2"])
        p.save()
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(QPen(STYLE["border"], 1))
        p.setBrush(g)
        p.drawRoundedRect(r, radius, radius)
        p.restore()


# ================================================================================ pulsanti
def _button_radius(b: QWidget) -> float:
    if b.property("pill"):
        return 9.0 if b.property("small") else 11.0
    return STYLE["radius"]


class _StateLayer(QWidget):
    """Velo sopra al pulsante: si accende piano al passaggio del mouse e al clic parte
    un'onda dal punto premuto. Non riceve il mouse."""

    def __init__(self, button: QAbstractButton):
        super().__init__(button)
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground)
        self.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.hover = 0.0
        self.ripple: tuple[QPointF, float] | None = None
        self.setGeometry(button.rect())
        self.show()
        self.raise_()

    def set_hover(self, on: bool):
        start, end = self.hover, (1.0 if on else 0.0)
        if start == end:
            return

        def step(v):
            self.hover = v
            self.update()
        tween(self, FAST if on else NORMAL, step, key="hover", start=start, end=end)

    def press(self, pos: QPointF):
        center = QPointF(pos)

        def step(t):
            self.ripple = (center, t)
            self.update()

        def done():
            self.ripple = None
            self.update()
        tween(self, SLOW + 140, step, done, key="ripple", curve=QEasingCurve.Type.OutQuad)

    def paintEvent(self, _):
        if self.hover <= 0.001 and self.ripple is None:
            return
        b = self.parentWidget()
        rect = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        radius = min(_button_radius(b), rect.height() / 2, rect.width() / 2)
        path = QPainterPath()
        path.addRoundedRect(rect, radius, radius)
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(Qt.PenStyle.NoPen)
        color = QColor(STYLE["text"])
        if self.hover > 0.001:
            color.setAlphaF(HOVER_ALPHA * self.hover)
            p.fillPath(path, color)
        if self.ripple is not None:
            center, t = self.ripple
            far = max(math.hypot(center.x() - x, center.y() - y)
                      for x in (rect.left(), rect.right()) for y in (rect.top(), rect.bottom()))
            p.setClipPath(path)
            color.setAlphaF(RIPPLE_ALPHA * min(1.0, (1.0 - t) * 1.6))
            p.setBrush(color)
            r = far * (0.2 + 0.8 * t)
            p.drawEllipse(center, r, r)
        p.end()


_BUTTON_EVENTS = {QEvent.Type.Enter, QEvent.Type.Leave, QEvent.Type.MouseButtonPress,
                  QEvent.Type.Resize, QEvent.Type.Hide, QEvent.Type.EnabledChange}


def _animated_button(obj) -> bool:
    if not isinstance(obj, QAbstractButton) or isinstance(obj, (QCheckBox, QRadioButton)):
        return False
    if obj.property("noMotion") or isinstance(obj.parentWidget(), QLineEdit):
        return False                    # pulsante "cancella" delle caselle: ha già il suo aspetto
    return True


class _Filter(QObject):
    """Filtro dell'applicazione: stato dei pulsanti e dialoghi che compaiono sfumando."""

    def eventFilter(self, obj, ev):
        t = ev.type()
        if t in _BUTTON_EVENTS:
            if _animated_button(obj):
                self._button(obj, t, ev)
        elif t == QEvent.Type.Show and not ev.spontaneous() and isinstance(obj, QDialog) and obj.isWindow() \
                and active() and not obj.property("noMotion"):
            obj.setWindowOpacity(0.0)
            fade_window(obj, FAST + 60)
        return False

    @staticmethod
    def _button(b, t, ev):
        layer = getattr(b, "_motion_layer", None)
        if t == QEvent.Type.Resize:
            if layer is not None:
                layer.setGeometry(b.rect())
            return
        if t in (QEvent.Type.Hide, QEvent.Type.EnabledChange):
            if layer is not None and (t == QEvent.Type.Hide or not b.isEnabled()):
                stop(layer, "hover")
                layer.hover = 0.0
                layer.update()
            return
        if layer is None:
            if t != QEvent.Type.Enter or not b.isEnabled():
                return
            layer = b._motion_layer = _StateLayer(b)
        if t == QEvent.Type.Enter:
            layer.raise_()
            layer.set_hover(b.isEnabled())
        elif t == QEvent.Type.Leave:
            layer.set_hover(False)
        elif t == QEvent.Type.MouseButtonPress and ev.button() == Qt.MouseButton.LeftButton and b.isEnabled():
            layer.press(ev.position())


def install(app: QApplication):
    """Filtro dei pulsanti e dei dialoghi (una volta sola per applicazione)."""
    global _filter
    if _filter is not None:
        return
    _filter = _Filter(app)
    if not _busy:
        app.installEventFilter(_filter)
