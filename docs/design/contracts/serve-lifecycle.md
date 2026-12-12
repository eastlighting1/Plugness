# Serve lifecycle foundations

WBS 3.9.1 / 3.9.2, IF-IPC-20: an authenticated remote `serve.start` on
the bound daemon returns the ordinary envelope with data `started:false`,
`reason:already_running`, actual process ID and bound endpoint. Server constructs
this immutable identity after successful bind/publication and supplies it to
each connection. Request fields cannot override it. Params must be absent or
an empty object; notifications receive no response. The shared operation checks
the live Operator guard, including rotation and terminal shutdown. It does not
restart a process, republish credentials, or write SQLite/Trail records.

Service tests cover strict params, missing context, missing authentication,
rotation, notification silence and unchanged approval/Trail state. An actual
Windows pipe test checks response IDs, actual bound identity, unchanged protected
token, no Trail writes and silence for a notification between requests.

The platform ConsoleShutdown guard provides Windows Ctrl+C/Break stop requests
via static atomics only. Installation is exclusive; Drop unregisters without
waiting, and uncertain removal permanently retains the singleton claim. Close,
logoff and OS shutdown events pass through because returning from a handler or
OS deadlines may terminate the process. Other registered handlers can intercept
events, and console attachment must remain stable during guard ownership. A
late callback may conservatively stop a later installation, but its static state
cannot become a dangling reference. Registration/reinstallation and callback
logic were tested; actual OS event delivery and signal-driven CLI shutdown have
not yet been tested. Non-Windows installation returns Unsupported.

CLI `plugness serve` is not yet exposed. IF-CLI-29 additionally requires Dispatcher,
Scaler, Hub, Egress Proxy, connector gateway, approval queue and Agent Watch.
The current runner implements approval IPC plus remote serve status only.
Remaining prerequisites include the actual exposed Workcell registry, validated
Domain routing, startup output/flush before blocking, and complete signal-driven
foreground lifecycle. Home security requires all actual exposed roots; passing
an empty list is not evidence that external Workcells are absent. The specified
project-internal default home conflicts with token exclusion from exposed project
trees, so a future launcher must resolve that conflict and use a verified external
home rather than weakening Home checks. No production daemon was installed.

Windows signal semantics follow Microsoft's [SetConsoleCtrlHandler](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler)
and [HandlerRoutine](https://learn.microsoft.com/en-us/windows/console/handlerroutine)
documentation.
