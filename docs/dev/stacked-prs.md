# Stacked pull requests

LapCraft stacks use one branch per layer, each PR targeting the branch below it until that layer merges into `main`.

## Rules

- Merge bottom-up. Never merge an upper PR into a non-`main` base.
- After a lower PR merges, retarget and rebase the next branch immediately.
- Do not delete a base branch until every PR above it has been retargeted and pushed.
- A closed PR whose base branch was deleted cannot be reopened or retargeted. Rebuild its commits on `origin/main` and open a replacement PR.

## Steps after a layer merges

```sh
git fetch origin
git switch <next-branch>
git rebase --onto origin/main <merged-branch> <next-branch>
git push --force-with-lease
gh pr edit <number> --base main
```

Verify `gh pr view <number> --json baseRefName,state` shows `main` and `OPEN`, and `git log origin/main..<next-branch>` contains only that layer's commits. Repeat for each branch above it.
