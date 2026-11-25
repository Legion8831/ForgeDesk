import os
import sys
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("AyatanaAppIndicator3", "0.1")
from gi.repository import AyatanaAppIndicator3 as Indicator, Gtk, GLib

indicator = Indicator.Indicator.new("forgedesk", "forgedesk", Indicator.IndicatorCategory.APPLICATION_STATUS)
menu = Gtk.Menu()
for label, command in [("Open ForgeDesk", "show"), ("Quit ForgeDesk", "quit")]:
    item = Gtk.MenuItem(label=label)
    item.connect("activate", lambda _, action: print(action, flush=True), command)
    menu.append(item)
menu.show_all()
indicator.set_menu(menu)
indicator.set_status(Indicator.IndicatorStatus.ACTIVE)
indicator.set_title("ForgeDesk")
GLib.io_add_watch(sys.stdin, GLib.IO_HUP | GLib.IO_ERR, lambda *_: Gtk.main_quit() or False)
Gtk.main()
