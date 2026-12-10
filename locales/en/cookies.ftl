# Cookies sheet: the workspace cookie jar in one table filtered by domain or name, the selected cookie
# edited below it, add and remove, and Clear All asked first.

cookies-title = Cookies
cookies-note = Workspace { $name } · saved on this { $platform ->
    [mac] Mac
   *[other] computer
  } only, never committed
cookies-search = Search
cookies-empty = No cookies stored for this workspace.
cookies-no-match = No cookie matches the search.
cookies-count = { $cookies ->
    [one] 1 cookie
   *[other] { $cookies } cookies
  } · { $domains ->
    [one] 1 domain
   *[other] { $domains } domains
  }
cookies-add = Add cookie
cookies-remove = Remove cookie
cookies-save = Save cookie
cookies-done = Done
cookies-import = Import JSON…
cookies-export = Export…
cookies-imported = { $count ->
    [one] Imported 1 cookie
   *[other] Imported { $count } cookies
  }
cookies-exported = { $count ->
    [one] Exported 1 cookie
   *[other] Exported { $count } cookies
  }
cookies-clear-all = Clear All…
cookies-clear-all-title = Clear every cookie?
cookies-clear-body = This cannot be undone. Requests sent later start without these cookies.
cookies-clear-confirm = Clear All
cookies-col-domain = Domain
cookies-col-name = Name
cookies-col-value = Value
cookies-col-path = Path
cookies-col-expires = Expires
cookies-col-flags = Flags
cookies-session = Session
cookies-flag-secure = Secure
cookies-flag-http-only = HttpOnly
cookies-flag-same-site = { $value }
