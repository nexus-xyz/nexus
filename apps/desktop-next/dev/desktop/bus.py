"""A desktop for tests, on the D-Bus session it is started in: a tray host and a notification server.
The test reads and clicks them through xyz.nexus.TestDesk. Start it under dbus-run-session, never on a person's bus."""

import json
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
WATCHER = "org.kde.StatusNotifierWatcher"
ITEM = "org.kde.StatusNotifierItem"
PROPS = "org.freedesktop.DBus.Properties"
NOTES = "org.freedesktop.Notifications"
MENU = "com.canonical.dbusmenu"
items, notes = [], {}


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCHER, in_signature="s", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        items.append((sender, service if service.startswith("/") else "/StatusNotifierItem"))

    @dbus.service.method(WATCHER, in_signature="s")
    def RegisterStatusNotifierHost(self, service):
        pass

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, _face, name):
        return {"IsStatusNotifierHostRegistered": dbus.Boolean(True), "ProtocolVersion": dbus.Int32(0)}.get(name, dbus.Array([], signature="s"))

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _face):
        return {"IsStatusNotifierHostRegistered": dbus.Boolean(True), "ProtocolVersion": dbus.Int32(0)}


class Notes(dbus.service.Object):
    last = 0

    @dbus.service.method(NOTES, out_signature="as")
    def GetCapabilities(self):
        return ["body", "actions", "body-markup"]

    @dbus.service.method(NOTES, out_signature="ssss")
    def GetServerInformation(self):
        return ("test", "nexus", "1", "1.2")

    @dbus.service.method(NOTES, in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, replaces, icon, title, body, actions, hints, timeout):
        Notes.last = replaces or Notes.last + 1
        notes[int(Notes.last)] = {"title": str(title), "body": str(body), "actions": [str(a) for a in actions], "open": True}
        return dbus.UInt32(Notes.last)

    @dbus.service.method(NOTES, in_signature="u")
    def CloseNotification(self, id):
        if int(id) in notes:
            notes[int(id)]["open"] = False
        self.NotificationClosed(id, 3)

    @dbus.service.signal(NOTES, signature="uu")
    def NotificationClosed(self, id, reason):
        pass

    @dbus.service.signal(NOTES, signature="us")
    def ActionInvoked(self, id, action):
        pass


def menu():
    sender, path = items[-1]
    where = dbus.Interface(bus.get_object(sender, path), PROPS).Get(ITEM, "Menu")
    return dbus.Interface(bus.get_object(sender, where), MENU)


def rows(node):
    id, props, children = node
    return {"id": int(id), "label": str(props.get("label", "")).replace("__", "_"), "enabled": bool(props.get("enabled", True)), "rows": [rows(child) for child in children]}


def flat(row):
    yield row
    for child in row["rows"]:
        yield from flat(child)


class Desk(dbus.service.Object):
    @dbus.service.method("xyz.nexus.TestDesk", out_signature="s")
    def Tray(self):
        return json.dumps(rows(menu().GetLayout(0, -1, dbus.Array([], signature="s"))[1])["rows"] if items else None)

    @dbus.service.method("xyz.nexus.TestDesk", in_signature="s", out_signature="s")
    def ClickTray(self, label):
        for row in flat(rows(menu().GetLayout(0, -1, dbus.Array([], signature="s"))[1])):
            if row["label"].startswith(label):
                menu().Event(row["id"], "clicked", dbus.String(""), dbus.UInt32(0))
                return json.dumps(True)
        return json.dumps(False)

    @dbus.service.method("xyz.nexus.TestDesk", out_signature="s")
    def Notes(self):
        return json.dumps(notes)

    @dbus.service.method("xyz.nexus.TestDesk", out_signature="s")
    def ClearNotes(self):
        notes.clear()
        return json.dumps(True)

    @dbus.service.method("xyz.nexus.TestDesk", in_signature="s", out_signature="s")
    def ClickNote(self, id):
        noted.ActionInvoked(dbus.UInt32(int(id)), "default")
        return json.dumps(True)


names = [dbus.service.BusName(name, bus) for name in (WATCHER, NOTES, "xyz.nexus.TestDesk")]
watcher = Watcher(bus, "/StatusNotifierWatcher")
noted = Notes(bus, "/org/freedesktop/Notifications")
desk = Desk(bus, "/desk")
print("ready", flush=True)
GLib.MainLoop().run()
