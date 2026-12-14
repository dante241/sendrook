# Workspace trust: the Alert before the first send that would run scripts, and the trust state shown
# in Workspace Settings.

trust-title = Do you trust the scripts in “{ $name }”?
# $parts: the non-zero parts of the count, already joined (trust-part-*).
trust-body = { $origin ->
    [git] This workspace came from Git and has
   *[other] This workspace has
  } { $total ->
    [one] 1 script
   *[other] { $total } scripts
  } ({ $parts }). They run in a sandbox but can read your variables and send requests.
trust-part-collection = collection
trust-part-folders = { $count ->
    [one] 1 folder
   *[other] { $count } folders
  }
trust-part-requests = { $count ->
    [one] 1 request
   *[other] { $count } requests
  }
trust-hint = Without trust you can still send every request; scripts and their tests are skipped.
trust-action-trust = Trust Workspace
trust-action-deny = Don’t Run Scripts
trust-action-review = Review Scripts…
trust-badge = Scripts need trust
trust-state-trusted = Trusted
trust-state-untrusted = Not trusted
trust-explain = Requests send, scripts are skipped until you trust this workspace.
trust-explain-trusted = Pre-request and test scripts run when you send.
trust-revoke = Revoke Trust
trust-open = Trust…
trust-open-only = Trust can be changed from the window of the open workspace.
trust-part-commands = { $count ->
    [one] 1 local command
   *[other] { $count } local commands
  }
trust-hint-commands = Local MCP commands do not start until you trust this workspace.
