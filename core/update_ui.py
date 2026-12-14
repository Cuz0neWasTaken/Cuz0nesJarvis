"""Asks the user before installing an update. GitHub work runs off the UI thread."""
import os
import threading

from PyQt6.QtCore import QObject, pyqtSignal
from PyQt6.QtWidgets import QMessageBox

from core import updater
from core.version import APP_VERSION
from memory.config_manager import load_api_keys


class UpdatePrompt(QObject):
    _found = pyqtSignal(object)
    _done  = pyqtSignal(str)          # "" on success, otherwise the error

    def __init__(self, ui):
        super().__init__()
        self._ui = ui
        self._found.connect(self._ask)
        self._done.connect(self._finish)

    def start(self) -> None:
        if load_api_keys().get("check_updates", True):
            threading.Thread(target=self._check, daemon=True).start()

    def _check(self):
        update = updater.check()
        if update:
            self._found.emit(update)

    def _ask(self, update):
        answer = QMessageBox.question(
            self._ui._win, "Jarvis update",
            f"Version {update.version} is available (you have {APP_VERSION}).\n\n"
            f"{update.notes}\n\nInstall it now? Jarvis will restart.",
        )
        if answer == QMessageBox.StandardButton.Yes:
            self._ui.write_log(f"SYS: Downloading update {update.version}...")
            threading.Thread(target=self._install, args=(update,), daemon=True).start()

    def _install(self, update):
        try:
            updater.install(update, lambda p: self._ui.write_log(f"SYS: Update {p}%"))
            self._done.emit("")
        except Exception as e:
            self._done.emit(str(e) or type(e).__name__)

    def _finish(self, error: str):
        if error:
            self._ui.write_log(f"ERR: Update failed: {error}")
            QMessageBox.warning(
                self._ui._win, "Jarvis update",
                f"Couldn't update: {error}\n\nYour current version is unchanged.",
            )
            return
        updater.restart()
        os._exit(0)
