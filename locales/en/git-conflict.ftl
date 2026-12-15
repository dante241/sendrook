# Git window content: a file's diff, a merge conflict resolved field by field, recent commits.

git-conflict-subtitle = Merge conflict · { $commits ->
    [one] pulled { $commits } commit
   *[other] pulled { $commits } commits
    } from { $remote }
git-conflict-hint = Resolve field by field. Only the request this file describes is affected.
git-conflict-field = Field
git-conflict-mine = Mine ({ $branch })
git-conflict-theirs = Theirs ({ $theirs })
git-conflict-keep = Keep
git-keep-mine = Mine
git-keep-theirs = Theirs
git-conflict-absent = not set
git-use-mine = Use Mine
git-use-theirs = Use Theirs
git-mark-resolved = Mark Resolved
git-merge-abort = Abort Merge
git-log-heading = Recent commits
git-log-you = you
git-diff-binary = Binary file
git-diff-empty = No changes
