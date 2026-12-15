# Git bar at the foot of the main window's sidebar, and the status letters of the sidebar rows.

# Ahead / behind the upstream (each only when above 0), then the number of changed files.
git-bar-summary = { $ahead ->
        [0] {""}
       *[other] ↑{ $ahead } ·{" "}
    }{ $behind ->
        [0] {""}
       *[other] ↓{ $behind } ·{" "}
    }{ $count ->
        [0] no changes
       *[other] { $count } changed
    }
git-bar-clean = No changes
git-bar-commit = Commit…
git-bar-no-repo = Not a Git repository
git-bar-init = Initialize
# Title of the error card when Initialize fails.
git-bar-init-failed = Could not initialize the Git repository
git-bar-missing = Git is not installed

# Name of a row's status, the title and accessible name of its letter.
git-mark-new = New
git-mark-modified = Modified
git-mark-conflicted = Conflict

# Status letters, the same in every language.
git-letter-new = A
git-letter-modified = M
git-letter-conflicted = !
