# Cookies sheet: the workspace cookie jar in one table filtered by domain or name, the selected cookie
# edited below it, add and remove, and Clear All asked first.

cookies-title = Cookies
cookies-note = Saved on this computer only, never committed to the workspace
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
cookies-flag-same-site = SameSite={ $value }
