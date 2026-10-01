"""Selettore eventi con sottomenu Non WCA events."""

from PyQt6.QtCore import QPoint
from PyQt6.QtWidgets import QComboBox, QMenu

from ..events import EVENTS


class EventSelector(QComboBox):
    wca_only = False
    training_only = False
    can_open = None         # funzione: False se il menu non deve aprirsi (timer in uso)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setSizeAdjustPolicy(QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.setMinimumContentsLength(12)

    def showPopup(self):
        if self.can_open is not None and not self.can_open():
            return
        menu = QMenu(self)
        non_wca = None
        for i in range(self.count()):
            event = EVENTS[self.itemData(i)]
            if self.wca_only and not event.wca:
                continue
            if self.training_only and not event.training:
                continue
            parent = menu
            if not event.wca:
                if non_wca is None:
                    menu.addSeparator()
                    non_wca = menu.addMenu("Non WCA events")
                parent = non_wca
            action = parent.addAction(self.itemIcon(i), self.itemText(i))
            action.setCheckable(True)
            action.setChecked(i == self.currentIndex())
            action.setEnabled(self.model().item(i).isEnabled())
            action.setData(i)
            action.setToolTip(event.hint)
        chosen = menu.exec(self.mapToGlobal(QPoint(0, self.height())))
        i = chosen.data() if chosen is not None else None
        menu.deleteLater()
        if i is not None:
            self.setCurrentIndex(i)
            self.activated.emit(i)
