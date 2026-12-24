# Releasing Web and Native from One Repository

## Introduction

Your website and your app share one repository, but they reach people in different ways. You may deploy your website many times a day. A new version of your app goes through a store, and people install it when their phone gets around to it.

You don't need a branch for each. Keep all of your work on `main`, deploy your website from it, and give each commit that you send to the stores a tag. The tag tells you later exactly what is on people's phones, and gives you a place to start when a released app needs a fix.

## Checking Before You Deploy

Pages, handlers, and `[[rules]]` reach installed apps with a deploy. Changes to the native app, such as a new plugin or tab, need a new build in the stores. [What Reaches Installed Apps](/updating-installed-apps/#what-reaches-installed-apps) lists both kinds.

You don't have to remember the list. Before a deploy, run `lairport diff` with the tag of the version that people have:

```sh
lairport diff app-v1.2.0+42
```

If a change needs a new build, the command names it:

```text
▲ These changes need a store release:
  permissions.camera changed.
```

Then release the app before the page that needs it, as [Releasing the App First](/updating-installed-apps/#releasing-the-app-first) describes.

Without a tag, the command compares with your newest `app-v*` tag. That may be a build that only your testers have, so name the tag while a new version is still in testing. If your checkout has no tags, such as in CI, run `git fetch --tags` first.

## Tagging a Release

A release tag has your app's version and its build number, in the form `app-v<version>+<build>`. For version 1.2.0 with build number 42, the tag is `app-v1.2.0+42`.

First, raise both numbers in your `lairport.toml` file:

```toml title="lairport.toml"
[app]
version = "1.2.0"
build = 42
```

Next, update the native files and commit them, along with any other change you have, because a tag can only name a commit:

```sh
lairport sync
git add lairport.toml apps/native
git commit --message "Release 1.2.0"
```

Then build the app, and add the `--tag` option when you submit it:

```sh
lairport build android --release
lairport submit android --tag
```

Once the store has the upload, the command tags the commit that the build was made from, even if you have committed more since:

```text
◆ Tagged commit 91cfd93 as app-v1.2.0+42.
```

The tag is only on your machine at first, so push it to share it with your team:

```sh
git push origin app-v1.2.0+42
```

Use the same version and build number for iOS and Android, and build both from the same commit. The second `submit --tag` then keeps the tag that is there. With `--build-number auto`, each store may get its own number, and so its own tag.

When the command can't make the tag, it stops with `submit::cannot_tag` before it uploads anything. This happens when the build had uncommitted changes, when it has no record of its commit, or when the tag already names another commit. The message tells you what to do.

If a version is in the stores already and has no tag, add one by hand, with the commit you built it from:

```sh
git tag app-v1.1.0+30 91cfd93
```

### When a Tag Starts Your Release

If GitHub Actions releases your app, as [Releasing from GitHub Actions](/releasing-to-the-stores/#releasing-from-github-actions) sets up, the order is the other way around. You push the tag, and the workflow builds and uploads the app:

```sh
git push origin main
git tag app-v1.2.0+42
git push origin app-v1.2.0+42
```

Never pass `--tag` in that case. Pushing the tag it makes would upload the same app again, so `submit --tag` stops with `submit::cannot_tag` when one of your workflows starts on the tag.

## Fixing a Released App

Say version 1.2.0 has a bug, and `main` already holds half of the next version. How you fix it depends on where the bug is:

- When the bug is in a page or a handler, fix it on `main` and deploy. Every installed app gets the fix, and you need no release.
- When it's in the native app and `main` is ready to release, fix it there and release `main`.
- When it's in the native app and `main` isn't ready, release the fix from a branch of its own.

### Releasing from a Branch

Start a branch from the tag of the version that people have, not from your newest tag. Name it after the version you're about to release:

```sh
git fetch --tags
git switch --create release/app-1.2.1 app-v1.2.0+42
```

Fix the bug there, or bring over a fix that `main` already has with `git cherry-pick`. Then raise the version, and choose a build number above every number you have uploaded, test builds from `main` too:

```toml title="lairport.toml"
[app]
version = "1.2.1"
build = 44
```

Run `lairport sync` with the Lairport version that made the released app, which is in `apps/native/.lairport-version`. A newer one also updates the native files, and your fix would bring more changes than you meant. [Trying New Pages in an Old App](/one-repository/#trying-new-pages-in-an-old-app) shows how to install that version beside your usual one. After you commit, check that the release holds only your fix:

```sh
lairport diff app-v1.2.0+42
```

Try the build on a phone, then release and tag it as you would any other version. If a tag starts your release, push the branch and the new tag. GitHub runs the workflow file from the tagged commit, so a version from before you added the file needs it on this branch too.

Keep deploying your website from `main`. The branch is only for the app.

### Merging the Fix Back

Merge the branch into `main` as soon as the fix is released. Otherwise, your next version brings the bug back, and `lairport diff` counts the missing fix as a change:

```sh
git switch main
git merge release/app-1.2.1
```

Git usually reports a conflict in `lairport.toml`, because both branches raised the build number. Keep the higher version, and set `build` above both numbers. Then run `lairport sync` to write the generated files again, as [Resolving Merge Conflicts](/one-repository/#resolving-merge-conflicts) shows. Once `main` has the merge, you may delete the branch. The tag stays.

## Next Steps

Read [Releasing to the Stores](/releasing-to-the-stores/) for signing, uploads, and the GitHub Actions workflow. [Updating Installed Apps](/updating-installed-apps/) shows how your pages can support older versions of your app, and [Shared Rust](/shared-rust/#keeping-old-apps-working) does the same for `crates/shared`.
