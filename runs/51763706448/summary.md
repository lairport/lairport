## 🛫 Screenshots: 1 job did not run, 10 of 88 screens and 85 server checks need a look

✅ 52 match · ❌ 0 differ · 🆕 26 new · ⚠️ 10 errors · ⛔ 1 did not run · 🗄️ 510 of 595 server checks pass · **[Open the gallery](https://lairport.github.io/lairport/runs/51763706448/)**

| Kit | iOS simulator | iOS simulator, iPad | Android emulator | Android · new pages, last release's app | Android · app upgraded from the last release | macOS desktop | Windows desktop | Linux desktop |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Hybrid starter kit | ⛔ | 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 | ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ | ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ | ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ | ✅ ✅ ✅ ✅ ✅ ✅ | ✅ ✅ ✅ ✅ ✅ ✅ | ✅ ✅ ✅ ✅ ✅ ✅ |
| Native starter kit | 🆕 🆕 ⚠️ 🆕 ⚠️ ⚠️ ⚠️ ⚠️ 🆕 ⚠️ ⚠️ ⚠️ ⚠️ ⚠️ | — | 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 | — | — | — | — | — |
| huis, an open source household app | — | — | ✅ ✅ ✅ ✅ ✅ | — | — | — | — | — |
| dont-text-them, an open source game | — | — | ✅ ✅ | — | — | — | — | — |
| Tabs, sheets, Back and a lost server | ❌ | ❌ | ✅ | — | — | — | — | ✅ |

<details open><summary><b>Hybrid starter kit · iOS simulator</b> ⛔</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>The check</b><br>⛔ Did not run</td><td>—</td><td>—</td><td>—</td></tr>
</table>


</details>

<details open><summary><b>Hybrid starter kit · iOS simulator, iPad</b> 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/login.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/dashboard.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/settings.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard in dark mode</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/dashboard-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Appearance settings in dark mode</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/appearance-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Safe areas</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/insets.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings with a larger text size</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/settings-large-text.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, right to left</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/ios-ipad/dashboard-rtl.png" width="150" alt="This run"></td><td>—</td></tr>
</table>

- ✅ A cold start asks for the first page once
- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ Settings' Log out signs the app out
- ✅ The app stays signed in when it closes right after the login
- ✅ The app stays signed in when an update is installed over it
- ✅ A page whose script is gone is loaded in full, and shows the error screen
- ✅ The Settings tab opens its own page from the error screen
- ✅ A page that fails on the server shows the Error page
- ✅ Home on the Error page opens the dashboard
- ✅ The page fails again
- ✅ Try again on the Error page opens the page once the server works
- ✅ A form that gets a 500 keeps the page and its text
- ✅ The form that got a 500 was sent once
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form that got a 502 was sent once
- ✅ A page that gets a proxy's 502 opens the offline page
- ✅ That page opens once the server answers
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ A deep link opens its page with its query, once
- ✅ A deep link that starts the app opens its page with its query, once
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server

</details>

<details><summary><b>Hybrid starter kit · Android emulator</b> ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.19% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.18% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.47% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard in dark mode</b><br>✅ Matches<br><sub>0.21% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Appearance settings in dark mode</b><br>✅ Matches<br><sub>0.32% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/appearance-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/appearance-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/appearance-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.26% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>A focused field stays above the keyboard</b><br>✅ Matches<br><sub>0.26% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets-keyboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets-keyboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/insets-keyboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.47% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.18% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ Settings' Log out signs the app out
- ✅ The app stays signed in when it closes right after the login
- ✅ The app stays signed in when an update is installed over it
- ✅ A page whose script is gone is loaded in full, and shows the error screen
- ✅ The Settings tab opens its own page from the error screen
- ✅ A page that fails on the server shows the Error page
- ✅ Home on the Error page opens the dashboard
- ✅ The page fails again
- ✅ Try again on the Error page opens the page once the server works
- ✅ A form that gets a 500 keeps the page and its text
- ✅ The form that got a 500 was sent once
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form that got a 502 was sent once
- ✅ A page that gets a proxy's 502 opens the offline page
- ✅ That page opens once the server answers
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ A focused field stays above the keyboard
- ✅ A deep link opens its page with its query, once
- ✅ A deep link that starts the app opens its page with its query, once
- ✅ The page's text follows the phone's text size
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server
- 🔁 The app left the screen during "The app stays signed in when an update is installed over it" and was relaunched for a second try: `12-25 09:49:12.390   522  2299 I ActivityManager: Killing 5810:com.example.mobile/u0a192 (adj 0): depends on provider com.google.android.gms/.fonts.provider.FontsProvider in dying proc com.google.android.gms.persistent (adj -10000)`

</details>

<details><summary><b>Hybrid starter kit · Android · new pages, last release's app</b> ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.07% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.25% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.20% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard in dark mode</b><br>✅ Matches<br><sub>0.30% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Appearance settings in dark mode</b><br>✅ Matches<br><sub>0.85% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/appearance-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/appearance-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/appearance-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.19% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>A focused field stays above the keyboard</b><br>✅ Matches<br><sub>0.19% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets-keyboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets-keyboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/insets-keyboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.22% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.18% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-previous/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ An older app says it lacks a command added since
- ✅ An older app plays haptics for new pages
- ✅ An older app shows toasts for new pages
- ✅ Saving the profile updates the user on the server
- ✅ Settings' Log out signs the app out
- ✅ The app stays signed in when it closes right after the login
- ✅ The app stays signed in when an update is installed over it
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ A focused field stays above the keyboard
- ✅ A deep link opens its page with its query, once
- ✅ A deep link that starts the app opens its page with its query, once
- ✅ The page's text follows the phone's text size
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server
- ✅ No page raised an unhandled rejection in an older app
- 🔁 The app left the screen during "The app stays signed in when it closes right after the login" and was relaunched for a second try: `12-25 09:46:15.645   524  2322 I ActivityManager: Killing 5619:com.example.app/u0a192 (adj 0): depends on provider com.google.android.gms/.fonts.provider.FontsProvider in dying proc com.google.android.gms.persistent (adj -10000)`

</details>

<details><summary><b>Hybrid starter kit · Android · app upgraded from the last release</b> ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.04% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.22% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.22% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard in dark mode</b><br>✅ Matches<br><sub>0.27% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Appearance settings in dark mode</b><br>✅ Matches<br><sub>0.88% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/appearance-dark.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/appearance-dark.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/appearance-dark.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.21% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>A focused field stays above the keyboard</b><br>✅ Matches<br><sub>0.21% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets-keyboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets-keyboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/insets-keyboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.22% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.18% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/android-upgrade/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ The new app, installed over the old one, opens still signed in
- ✅ The new app says it has the command the upgrade added
- ✅ Saving the profile updates the user on the server
- ✅ Settings' Log out signs the app out
- ✅ The app stays signed in when it closes right after the login
- ✅ The app stays signed in when an update is installed over it
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ A focused field stays above the keyboard
- ✅ A deep link opens its page with its query, once
- ✅ A deep link that starts the app opens its page with its query, once
- ✅ The page's text follows the phone's text size
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server
- 🔁 The app left the screen during "Dashboard, with the native header and tab bar" and was relaunched for a second try: `12-25 09:50:03.320   531  2043 I ActivityManager: Killing 5396:com.example.app/u0a192 (adj 0): depends on provider com.google.android.gms/.fonts.provider.FontsProvider in dying proc com.google.android.gms.persistent (adj -10000)`

</details>

<details><summary><b>Hybrid starter kit · macOS desktop</b> ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.04% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-macos/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ A page whose script is gone is loaded in full, and shows the error screen
- ✅ Try again loads that page again
- ✅ Try again opens the page once its script is back
- ✅ A page that fails on the server shows the Error page
- ✅ Home on the Error page opens the dashboard
- ✅ The page fails again
- ✅ Try again on the Error page opens the page once the server works
- ✅ A form that gets a 500 keeps the page and its text
- ✅ The form that got a 500 was sent once
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form that got a 502 was sent once
- ✅ A page that gets a proxy's 502 opens the offline page
- ✅ That page opens once the server answers
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server

</details>

<details><summary><b>Hybrid starter kit · Windows desktop</b> ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.42% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.38% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.38% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.08% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.08% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.09% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-windows/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ A page whose script is gone is loaded in full, and shows the error screen
- ✅ Try again loads that page again
- ✅ Try again opens the page once its script is back
- ✅ A page that fails on the server shows the Error page
- ✅ Home on the Error page opens the dashboard
- ✅ The page fails again
- ✅ Try again on the Error page opens the page once the server works
- ✅ A form that gets a 500 keeps the page and its text
- ✅ The form that got a 500 was sent once
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form that got a 502 was sent once
- ✅ A page that gets a proxy's 502 opens the offline page
- ✅ That page opens once the server answers
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server

</details>

<details><summary><b>Hybrid starter kit · Linux desktop</b> ✅ ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Safe areas</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/insets.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/insets.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/insets.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Settings with a larger text size</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings-large-text.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings-large-text.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/settings-large-text.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Dashboard, right to left</b><br>✅ Matches<br><sub>0.00% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard-rtl.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard-rtl.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/hybrid/desktop-linux/dashboard-rtl.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ A page whose script is gone is loaded in full, and shows the error screen
- ✅ Try again loads that page again
- ✅ Try again opens the page once its script is back
- ✅ A page that fails on the server shows the Error page
- ✅ Home on the Error page opens the dashboard
- ✅ The page fails again
- ✅ Try again on the Error page opens the page once the server works
- ✅ A form that gets a 500 keeps the page and its text
- ✅ The form that got a 500 was sent once
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form that got a 502 was sent once
- ✅ A page that gets a proxy's 502 opens the offline page
- ✅ That page opens once the server answers
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ✅ No session or CSRF cookie in the device log
- ✅ Deleting the account removes the user on the server

</details>

<details open><summary><b>Native starter kit · iOS simulator</b> 🆕 🆕 ⚠️ 🆕 ⚠️ ⚠️ ⚠️ ⚠️ 🆕 ⚠️ ⚠️ ⚠️ ⚠️ ⚠️</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/login.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Register, a native screen without the header</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/register.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Verify email, a native screen</b><br>⚠️ Error<br><sub>Expected ^/verify-email$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/verify-email.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Forgot password, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/forgot-password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Reset password, a native screen</b><br>⚠️ Error<br><sub>Expected ^/reset-password/, but the app showed /reset-password.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/reset-password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, a native screen with the user's name from its props</b><br>⚠️ Error<br><sub>Expected ^/dashboard$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/dashboard.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Notes, a native list</b><br>⚠️ Error<br><sub>Expected ^/notes$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/notes.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Profile settings, a native screen with the user's email</b><br>⚠️ Error<br><sub>Expected ^/settings/profile$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/settings.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>The last field with the keyboard, on its side</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/settings-landscape.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Password settings, a native screen</b><br>⚠️ Error<br><sub>Expected ^/settings/password$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Appearance settings, a native screen</b><br>⚠️ Error<br><sub>Expected ^/settings/appearance$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/appearance.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard in dark mode</b><br>⚠️ Error<br><sub>Expected ^/dashboard$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/dashboard-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings with a larger text size</b><br>⚠️ Error<br><sub>Expected ^/settings/profile$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/settings-large-text.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Notes, right to left</b><br>⚠️ Error<br><sub>Expected ^/notes$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/ios/notes-rtl.png" width="150" alt="This run"></td><td>—</td></tr>
</table>

- ✅ A cold start asks for the first page once
- ❌ Registering on the native screen asks for a verified email (expected `the control to answer`, got `The password field held "•" after typing.`)
- ❌ Registering creates the user on the server (expected `1`, got `0`)
- ❌ The native screen sends another verification link (expected `the control to answer`, got `No submit to tap on the native screen: Error: No accessibility element matched --label 'submit'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ With a verified email, the native dashboard opens (expected `the control to answer`, got `No I've verified my email to tap on the native screen: Error: No accessibility element matched --label 'I've verified my email'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Log out on the native settings screen opens the login screen (expected `the control to answer`, got `No Log out on the native screen after scrolling down.`)
- ✅ Log out on the native settings screen signs the app out
- ✅ After a log out, the phone keeps no page
- ❌ The native screen sends a reset link (expected `the control to answer`, got `No email to tap on the native screen: Error: No accessibility element matched --label 'email'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Reset password, a native screen (expected `ada@example.com on the native screen`, got `App | Vertical scroll bar, 1 page | 0% | Horizontal scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Horizontal scroll bar, 1 page | 0%`)
- ❌ The reset screen saves a new password and opens the login screen (expected `the control to answer`, got `No password on the native screen after scrolling down.`)
- ❌ A wrong password on the native login screen shows the error (expected `the control to answer`, got `No email to tap on the native screen: Error: No accessibility element matched --label 'email'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The right password on the native login screen opens the dashboard (expected `the control to answer`, got `No email to tap on the native screen: Error: No accessibility element matched --label 'email'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Of the native pages, the phone keeps only the dashboard (expected `Dashboard`, got `none`)
- ❌ A deep link with odd characters opens its page (expected `/dashboard?filter=a|b{c}^d, loaded once`, got `/login, loaded 0 times`)
- ❌ That link's page is the native dashboard (expected `Welcome back, Ada Lovelace. on the native screen`, got `App | Create an account | Name | Name | Ada Lovelace | Email address | Email address | ada@example.com | Password | Password | • | Confirm password | Confirm password | • | Create account | Already have an account? Log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Forgot password | Enter your email to receive a password reset link. | Email address | Email address | Email password reset link | Return to log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ❌ That link's page is the native dashboard (expected `/dashboard?filter=a|b{c}^d, drawn by the native screen`, got `/login, drawn by the native screen`)
- ❌ The native list says that it is empty (expected `You have no notes yet. on the native screen`, got `App | Create an account | Name | Name | Ada Lovelace | Email address | Email address | ada@example.com | Password | Password | • | Confirm password | Confirm password | • | Create account | Already have an account? Log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Forgot password | Enter your email to receive a password reset link. | Email address | Email address | Email password reset link | Return to log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ❌ New note opens the native form (expected `the control to answer`, got `No New note to tap on the native screen: Error: No accessibility element matched --label 'New note'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The native form saves a note (expected `the control to answer`, got `No title on the native screen after scrolling down.`)
- ❌ The note is on the server (expected `1`, got `0`)
- ❌ Back from a new note opens the list, not the form (expected `the control to answer`, got `No Back to tap on the native screen: Error: No accessibility element matched --label 'Back'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ A form on a slow server is saved (expected `the control to answer`, got `No title on the native screen after scrolling down.`)
- ❌ Two taps on its button sent it once (expected `1 of POST /notes`, got `0`)
- ❌ A form without an answer says so and keeps its text (expected `the control to answer`, got `No title on the native screen after scrolling down.`)
- ❌ The same form goes through once the server answers (expected `the control to answer`, got `No submit to tap on the native screen: Error: No accessibility element matched --label 'submit'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ It had the same idempotency key again (expected `one key for more than one POST /notes`, got `0 with `)
- ❌ Its note is on the server once (expected `1`, got `0`)
- ❌ The search shows only the note it finds, with no step for Back (expected `the control to answer`, got `No search on the native screen after scrolling down.`)
- ❌ A tap on the note opens it (expected `the control to answer`, got `No Buy milk to tap on the native screen: Error: No accessibility element matched --label 'Buy milk'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Edit opens the native form (expected `the control to answer`, got `No Edit to tap on the native screen: Error: No accessibility element matched --label 'Edit'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The native form changes a note (expected `the control to answer`, got `No title on the native screen after scrolling down.`)
- ❌ The change is on the server (expected `1`, got `0`)
- ❌ Deleting a note asks first (expected `the control to answer`, got `No Delete to tap on the native screen: Error: No accessibility element matched --label 'Delete'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Cancel closes the question (expected `the control to answer`, got `No Cancel to tap on the native screen: Error: No accessibility element matched --label 'Cancel'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Cancel keeps the note (expected `1`, got `0`)
- ❌ Use Delete on the native screen (expected `the control to answer`, got `No Delete to tap on the native screen: Error: No accessibility element matched --label 'Delete'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The question deletes the note and opens the list (expected `the control to answer`, got `No submit to tap on the native screen: Error: No accessibility element matched --label 'submit'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ✅ The note is gone from the server
- ❌ Notes, a native list (expected `Row 2 on the native screen`, got `App | Create an account | Name | Name | Ada Lovelace | Email address | Email address | ada@example.com | Password | Password | • | Confirm password | Confirm password | • | Create account | Already have an account? Log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Forgot password | Enter your email to receive a password reset link. | Email address | Email address | Email password reset link | Return to log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ✅ Notes, a native list
- ❌ Scrolling loads the second page, with no step for Back (expected `the control to answer`, got `No Row 30 on the native screen after scrolling down.`)
- ❌ Row 30 opens its note (expected `the control to answer`, got `No Row 30 to tap on the native screen: Error: No accessibility element matched --label 'Row 30'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Back returns to row 30 (expected `the control to answer`, got `No Back to tap on the native screen: Error: No accessibility element matched --label 'Back'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Row 30 opens its note for the swipe (expected `the control to answer`, got `No Row 30 to tap on the native screen: Error: No accessibility element matched --label 'Row 30'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ A swipe back over a native screen returns to row 30 (expected `Row 30 on the native screen`, got `App | Create an account | Name | Name | Ada Lovelace | Email address | Email address | ada@example.com | Password | Password | • | Confirm password | Confirm password | • | Create account | Already have an account? Log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Forgot password | Enter your email to receive a password reset link. | Email address | Email address | Email password reset link | Return to log in | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ❌ A swipe back over a native screen returns to row 30 (expected `/notes, drawn by the native screen`, got `/login, drawn by the native screen`)
- ❌ Row 15 opens its note (expected `the control to answer`, got `No Row 15 on the native screen after scrolling down.`)
- ❌ Another tab opens over the note (expected `the control to answer`, got `No Home to tap on the native screen: Error: No accessibility element matched --label 'Home'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The tab returns to the note (expected `the control to answer`, got `No Notes to tap on the native screen: Error: No accessibility element matched --label 'Notes'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Back returns to row 15 after a visit to another tab (expected `the control to answer`, got `No Back to tap on the native screen: Error: No accessibility element matched --label 'Back'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The app starts again with the new rules (expected `/dashboard, drawn by the native screen, full loads: 1`, got `/login, drawn by the native screen, full loads: 1`)
- ❌ Row 30 opens its note in a sheet (expected `the control to answer`, got `No Row 30 on the native screen after scrolling down.`)
- ❌ Closing the sheet returns to row 30 (expected `the control to answer`, got `No Close to tap on the native screen: Error: No accessibility element matched --label 'Close'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The app starts again with the kit's own rules (expected `/dashboard, drawn by the native screen, full loads: 1`, got `/login, drawn by the native screen, full loads: 1`)
- ❌ A native form sends a file of 2 MB to a PATCH route (expected `the control to answer`, got `No Send 2 MB to tap on the native screen: Error: No accessibility element matched --label 'Send 2 MB'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The server got every byte of the file (expected `check.bin 2097152 1e075c8d478ad21844e33e830a695ef03a4d2488b69ee275bd8947618bb1be1e`, got ``)
- ❌ A native form refuses a file of 11 MB and says why (expected `the control to answer`, got `No Send 11 MB to tap on the native screen: Error: No accessibility element matched --label 'Send 11 MB'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ The file of 11 MB never left the phone (expected `1 of POST /upload`, got `0`)
- ❌ Profile settings, a native screen with the user's email (expected `ada@example.com on the native screen`, got `App | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ❌ The native profile screen saves (expected `the control to answer`, got `No name on the native screen after scrolling down.`)
- ❌ Saving the profile updates the user on the server (expected `Ada King`, got ``)
- ❌ An error for a field that the screen doesn't draw shows on it (expected `the control to answer`, got `No Add your phone number. on the native screen after scrolling down.`)
- ❌ Its button opens the web page (expected `the control to answer`, got `No Continue on the web page on the native screen after scrolling down.`)
- ❌ A dashboard whose props don't fit the screen opens as the web page (expected `the control to answer`, got `No Home to tap on the native screen: Error: No accessibility element matched --label 'Home'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ A plain page at a native path shows within a second (expected `#2563eb in the middle of the screen a second after the page came`, got `#f2f2f7`)
- ✅ The login page of another origin gets no native screen
- ❌ The app's own server has its native screens again (expected `Welcome back, Ada King. on the native screen`, got `App | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0%`)
- ❌ The native screen stays as the phone turns (expected `ada@example.com on the native screen`, got `App | Log in to your account | Email address | Email address | Password | Password | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 2 pages | 0% | Vertical scroll bar, 2 pages | 0% | Padding-Left | q | w | e | r | t | y | u | i | o | p | Padding-Right | Padding-Left | a | s | d | f | g | h | j | k | l | Padding-Right | shift | Padding-Left | z | x | c | v | b | n | m | Padding-Right | delete | numbers |   | @ | . | next`)
- ❌ The native screen stays as the phone turns (expected `/settings/profile, drawn by the native screen`, got `/login, drawn by the native screen`)
- ❌ The delete dialog opens on its side (expected `the control to answer`, got `No Delete account on the native screen after scrolling down.`)
- ❌ The delete dialog closes on its side (expected `the control to answer`, got `No Cancel on the native screen after scrolling down.`)
- ❌ The native password screen changes the password (expected `the control to answer`, got `No current_password on the native screen after scrolling down.`)
- ❌ The app logs out to try the login form (expected `the control to answer`, got `No Log out on the native screen after scrolling down.`)
- ✅ A page without a server opens the offline page
- ✅ That page opens once the server answers
- ✅ A server error shows its message and keeps the typed email
- ✅ A server error shows its message and keeps the typed email
- ✅ A server error shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ❌ The same form logs in once the server takes it (expected `Welcome back, Ada King. on the native screen`, got `App | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address, These credentials do not match our records. | ada@example.com | These credentials do not match our records. | Password | Password | ••••••••••••••••••• | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Padding-Left | Padding-Right | Padding-Left | Padding-Right | Padding-Left | Padding-Right | q | w | e | r | t | y | u | i | o | p | a | s | d | f | g | h | j | k | l | shift | z | x | c | v | b | n | m | delete | numbers |   | done`)
- ❌ The same form logs in once the server takes it (expected `/dashboard, drawn by the native screen`, got `/login, drawn by the native screen`)
- ❌ Appearance settings, a native screen (expected `System on the native screen`, got `App | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Log in to your account | Email address | Email address | ada@example.com | Password | Password | ••••••••••••••••••• | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Padding-Left | Padding-Right | Padding-Left | Padding-Right | Padding-Left | Padding-Right | q | w | e | r | t | y | u | i | o | p | a | s | d | f | g | h | j | k | l | shift | z | x | c | v | b | n | m | delete | numbers |   | done`)
- ❌ Dark on the native appearance screen (expected `the control to answer`, got `No Dark to tap on the native screen: Error: No accessibility element matched --label 'Dark'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Use System on the native screen (expected `the control to answer`, got `No System to tap on the native screen: Error: No accessibility element matched --label 'System'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Deleting the account asks first (expected `the control to answer`, got `No Delete account on the native screen after scrolling down.`)
- ❌ Cancel closes the delete dialog (expected `the control to answer`, got `No Cancel to tap on the native screen: Error: No accessibility element matched --label 'Cancel'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ Cancel keeps the account (expected `1`, got `0`)
- ❌ Use Delete account on the native screen (expected `the control to answer`, got `No Delete account on the native screen after scrolling down.`)
- ❌ A wrong password shows in the delete dialog (expected `The password is incorrect. on the native screen`, got `App | Log in to your account | Email address | Email address | Password | Password | ••••••••••••••••••• | Remember me | 1 | Remember me | 1 | Log in | Forgot your password? | Create an account | Vertical scroll bar, 1 page | 0% | Vertical scroll bar, 1 page | 0% | Padding-Left | q | w | e | r | t | y | u | i | o | p | Padding-Right | Padding-Left | a | s | d | f | g | h | j | k | l | Padding-Right | shift | Padding-Left | z | x | c | v | b | n | m | Padding-Right | delete | numbers |   | done`)
- ✅ The delete dialog deletes the account and opens the login screen
- ✅ Deleting the account removes the user on the server
- ✅ After that, the phone keeps no page of the account
- ✅ No session or CSRF cookie in the device log

</details>

<details open><summary><b>Native starter kit · Android emulator</b> 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕 🆕</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/login.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Register, a native screen without the header</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/register.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Verify email, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/verify-email.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Forgot password, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/forgot-password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Reset password, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/reset-password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, a native screen with the user's name from its props</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/dashboard.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Notes, a native list</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/notes.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Profile settings, a native screen with the user's email</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/settings.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Password settings, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/password.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Appearance settings, a native screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/appearance.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dark on the native appearance screen</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/appearance-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard in dark mode</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/dashboard-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings with a larger text size</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/settings-large-text.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Notes, right to left</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/native/android/notes-rtl.png" width="150" alt="This run"></td><td>—</td></tr>
</table>

- ✅ Registering on the native screen asks for a verified email
- ✅ Registering creates the user on the server
- ✅ The native screen sends another verification link
- ✅ With a verified email, the native dashboard opens
- ✅ With a verified email, the native dashboard opens
- ✅ Log out on the native settings screen opens the login screen
- ✅ Log out on the native settings screen signs the app out
- ✅ After a log out, the phone keeps no page
- ✅ The native screen sends a reset link
- ✅ Reset password, a native screen
- ✅ The reset screen saves a new password and opens the login screen
- ✅ The reset screen saves a new password and opens the login screen
- ✅ A wrong password on the native login screen shows the error
- ✅ The right password on the native login screen opens the dashboard
- ✅ The right password on the native login screen opens the dashboard
- ✅ Of the native pages, the phone keeps only the dashboard
- ✅ A deep link with odd characters opens its page
- ✅ That link's page is the native dashboard
- ✅ That link's page is the native dashboard
- ✅ The native list says that it is empty
- ✅ New note opens the native form
- ✅ The native form saves a note
- ✅ The note is on the server
- ✅ Back from a new note opens the list, not the form
- ✅ Back from a new note opens the list, not the form
- ✅ A form on a slow server is saved
- ✅ Two taps on its button sent it once
- ✅ A form without an answer says so and keeps its text
- ✅ A form without an answer says so and keeps its text
- ✅ A form without an answer says so and keeps its text
- ✅ The same form goes through once the server answers
- ✅ It had the same idempotency key again
- ✅ Its note is on the server once
- ✅ The search shows only the note it finds, with no step for Back
- ✅ The search shows only the note it finds, with no step for Back
- ✅ The search shows only the note it finds, with no step for Back
- ✅ A tap on the note opens it
- ✅ Edit opens the native form
- ✅ The native form changes a note
- ✅ The change is on the server
- ✅ Deleting a note asks first
- ✅ Cancel closes the question
- ✅ Cancel keeps the note
- ✅ The question deletes the note and opens the list
- ✅ The question deletes the note and opens the list
- ✅ The note is gone from the server
- ✅ Notes, a native list
- ✅ Notes, a native list
- ✅ Scrolling loads the second page, with no step for Back
- ✅ Scrolling loads the second page, with no step for Back
- ✅ Row 30 opens its note
- ✅ Row 30 opens its note
- ✅ Back returns to row 30
- ✅ Back returns to row 30
- ✅ Row 15 opens its note
- ✅ Row 15 opens its note
- ✅ Another tab opens over the note
- ✅ The tab returns to the note
- ✅ Back returns to row 15 after a visit to another tab
- ✅ Back returns to row 15 after a visit to another tab
- ✅ The app starts again with the new rules
- ✅ Row 30 opens its note in a sheet
- ✅ Row 30 opens its note in a sheet
- ✅ Closing the sheet returns to row 30
- ✅ Closing the sheet returns to row 30
- ✅ The app starts again with the kit's own rules
- ✅ A native form sends a file of 2 MB to a PATCH route
- ✅ A native form sends a file of 2 MB to a PATCH route
- ✅ The server got every byte of the file
- ✅ A native form refuses a file of 11 MB and says why
- ✅ A native form refuses a file of 11 MB and says why
- ✅ The file of 11 MB never left the phone
- ✅ Profile settings, a native screen with the user's email
- ✅ The native profile screen saves
- ✅ Saving the profile updates the user on the server
- ✅ An error for a field that the screen doesn't draw shows on it
- ✅ Its button opens the web page
- ✅ A dashboard whose props don't fit the screen opens as the web page
- ✅ A plain page at a native path shows within a second
- ✅ The login page of another origin gets no native screen
- ✅ The app's own server has its native screens again
- ✅ The native password screen changes the password
- ✅ The app logs out to try the login form
- ✅ A page without a server opens the offline page
- ✅ That page opens once the server answers
- ✅ A server error shows its message and keeps the typed email
- ✅ A server error shows its message and keeps the typed email
- ✅ A server error shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ Too many logins shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ A closed connection shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ✅ An expired page shows its message and keeps the typed email
- ✅ The same form logs in once the server takes it
- ✅ The same form logs in once the server takes it
- ✅ Appearance settings, a native screen
- ✅ The native dashboard shows again after Android makes the activity again
- ✅ Deleting the account asks first
- ✅ Cancel closes the delete dialog
- ✅ Cancel keeps the account
- ✅ A wrong password shows in the delete dialog
- ✅ The delete dialog deletes the account and opens the login screen
- ✅ Deleting the account removes the user on the server
- ✅ After that, the phone keeps no page of the account
- ✅ No session or CSRF cookie in the device log

</details>

<details><summary><b>huis, an open source household app · Android emulator</b> ✅ ✅ ✅ ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/login.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/login.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/login.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Shopping list</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Shopping list with an item</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list-item.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list-item.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/shopping-list-item.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Notes</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/notes.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/notes.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/notes.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Expenses</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/expenses.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/expenses.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/huis/android/expenses.diff.png" width="150" alt="Difference"></td></tr>
</table>

- ✅ Adding an item saves it on the server
- ✅ No session or CSRF cookie in the device log

</details>

<details><summary><b>dont-text-them, an open source game · Android emulator</b> ✅ ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Pick three red flags</b><br>✅ Matches<br><sub>0.76% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/first-page.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/first-page.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/first-page.diff.png" width="150" alt="Difference"></td></tr>
<tr><td><b>Three red flags picked, and the monster they make</b><br>✅ Matches<br><sub>0.03% of pixels differ</sub></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/three-flags.reference.png" width="150" alt="Reference"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/three-flags.png" width="150" alt="This run"></td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51763706448/dont-text-them/android/three-flags.diff.png" width="150" alt="Difference"></td></tr>
</table>


</details>

<details><summary><b>Tabs, sheets, Back and a lost server · iOS simulator</b> ❌</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
</table>

- ✅ A cold start asks for the first page once
- ✅ The first tab opens, without a Back
- ✅ A tab opens its page as an Inertia visit
- ✅ A page below a tab's own keeps the tab selected
- ✅ Another tab opens its own page
- ✅ A tab returns to the page it last showed, for a guest too
- ✅ The selected tab goes back to its own page
- ✅ The selected tab reloads its own page
- ✅ A second page opens in the tab
- ✅ Another tab opens over two pages
- ✅ The tab returns to its second page
- ✅ Back stays in the tab after a tab switch
- ✅ Back ends at the tab's own page, which has no Back
- ✅ The last note of the list opens
- ✅ Back returns to the list at its scroll position
- ✅ Three filter values replace each other
- ✅ One Back after three filter values returns to the list
- ✅ A second page opens in the sheet
- ✅ Close leaves a sheet of two pages for the page under it
- ✅ A swipe down closes a sheet of two pages
- ✅ A form's redirect closes the sheet and opens under it
- ✅ Back from there returns to the list, not to the sheet
- ✅ The page's Save button in the sheet's bar sends the form, and goes with the sheet
- ✅ Pulling down reloads the page
- ✅ A page under no tab hides the tab bar
- ✅ Pulling down does nothing where a rule turns it off
- ✅ Back returns from it to the tab
- ✅ The header's first button acts
- ✅ The header's second button, with an icon, acts
- ✅ The third button acts from the menu
- ✅ The page's own menu item acts
- ✅ The app's own menu item follows the page's, and the next page drops the buttons
- ✅ A filter button in the header acts
- ✅ The filter button stays after the query changes
- ✅ The next page drops the filter button
- ✅ Back asks a page with an onBack handler, and stays
- ❌ A swipe back asks it too, and stays (expected `/home/unsaved?asked=2, under Home`, got `/home/unsaved?asked=1, under Home`)
- ✅ The tab leaves that page
- ✅ The list opens for the swipe
- ✅ A swipe back returns to the list at its scroll position
- ✅ A swipe on a tab's own page does nothing
- ✅ A swipe in a sheet does nothing
- ✅ Close leaves the sheet after the swipe
- ✅ Right to left, a swipe from the left edge does nothing
- ✅ Right to left, a swipe from the right edge goes back
- ✅ The action sheet answers with the action
- ✅ The login page is under no tab
- ✅ Ada signs in
- ✅ Ada opens her Account tab
- ✅ Ada opens a page below the Account tab's own
- ✅ Ada logs out
- ✅ Grace signs in
- ✅ A tab opens its own page for the next user, not the last user's
- ✅ No session cookie in the device log
- ✅ A page that throws shows the error screen
- ✅ Try again loads the page again
- ✅ The Home tab opens its page from the error screen
- ✅ Without its server, the app opens on the offline page
- ✅ A tab tapped on the offline page opens once the server answers
- ✅ The list opens
- ✅ A link without a server opens the offline page, and keeps the tab
- ✅ The link's page opens once the server answers
- ✅ The first tab opens its own page after that
- ✅ A refresh without a server keeps the page and its text
- ✅ A form without a server keeps the page and its text
- ✅ A form that gets no answer keeps the page and its text
- ✅ The form fails when the server goes away
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form goes through once the server answers
- ✅ A link that gets a 502 opens the offline page
- ✅ That link's page opens once the server answers
- ✅ A full load that gets a 502 opens the offline page
- ✅ That page opens once the server answers

</details>

<details><summary><b>Tabs, sheets, Back and a lost server · iOS simulator, iPad</b> ❌</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
</table>

- ✅ A cold start asks for the first page once
- ✅ The first tab opens, without a Back
- ✅ A tab opens its page as an Inertia visit
- ✅ A page below a tab's own keeps the tab selected
- ✅ Another tab opens its own page
- ✅ A tab returns to the page it last showed, for a guest too
- ✅ The selected tab goes back to its own page
- ✅ The selected tab reloads its own page
- ✅ A second page opens in the tab
- ✅ Another tab opens over two pages
- ✅ The tab returns to its second page
- ✅ Back stays in the tab after a tab switch
- ✅ Back ends at the tab's own page, which has no Back
- ✅ The last note of the list opens
- ✅ Back returns to the list at its scroll position
- ✅ Three filter values replace each other
- ✅ One Back after three filter values returns to the list
- ✅ A second page opens in the sheet
- ✅ Close leaves a sheet of two pages for the page under it
- ✅ A swipe down closes a sheet of two pages
- ✅ A form's redirect closes the sheet and opens under it
- ✅ Back from there returns to the list, not to the sheet
- ✅ The page's Save button in the sheet's bar sends the form, and goes with the sheet
- ✅ Pulling down reloads the page
- ✅ A page under no tab hides the tab bar
- ✅ Pulling down does nothing where a rule turns it off
- ✅ Back returns from it to the tab
- ✅ The header's first button acts
- ✅ The header's second button, with an icon, acts
- ✅ The third button acts from the menu
- ✅ The page's own menu item acts
- ✅ The app's own menu item follows the page's, and the next page drops the buttons
- ✅ A filter button in the header acts
- ✅ The filter button stays after the query changes
- ✅ The next page drops the filter button
- ✅ Back asks a page with an onBack handler, and stays
- ❌ A swipe back asks it too, and stays (expected `/home/unsaved?asked=2, under Home`, got `/home/unsaved?asked=1, under Home`)
- ✅ The tab leaves that page
- ✅ The list opens for the swipe
- ❌ A swipe back returns to the list at its scroll position (expected `/notes, scrolled down, under Notes`, got `/notes/40, at the top, under Notes`)
- ❌ A swipe on a tab's own page does nothing (expected `/notes, under Notes`, got `/notes/40, under Notes`)
- ❌ A swipe in a sheet does nothing (expected `/notes/create`, got `/notes/40`)
- ❌ Close leaves the sheet after the swipe (expected `the control to answer`, got `No Close to tap on the native screen: Error: No accessibility element matched --label 'Close'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ✅ Right to left, a swipe from the left edge does nothing
- ❌ Right to left, a swipe from the right edge goes back (expected `/notes, under Notes`, got `/notes/7, under Notes`)
- ✅ The action sheet answers with the action
- ✅ The page and its tab stay as the iPad turns
- ✅ A tab opens its page on an iPad on its side
- ✅ A sheet closes on an iPad on its side
- ✅ The action sheet answers on an iPad on its side
- ✅ The page stays as the iPad turns back
- ✅ The login page is under no tab
- ✅ Ada signs in
- ✅ Ada opens her Account tab
- ✅ Ada opens a page below the Account tab's own
- ✅ Ada logs out
- ✅ Grace signs in
- ✅ A tab opens its own page for the next user, not the last user's
- ✅ No session cookie in the device log
- ✅ A page that throws shows the error screen
- ✅ Try again loads the page again
- ✅ The Home tab opens its page from the error screen
- ✅ Without its server, the app opens on the offline page
- ✅ A tab tapped on the offline page opens once the server answers
- ✅ The list opens
- ✅ A link without a server opens the offline page, and keeps the tab
- ✅ The link's page opens once the server answers
- ✅ The first tab opens its own page after that
- ✅ A refresh without a server keeps the page and its text
- ✅ A form without a server keeps the page and its text
- ✅ A form that gets no answer keeps the page and its text
- ✅ The form fails when the server goes away
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form goes through once the server answers
- ✅ A link that gets a 502 opens the offline page
- ✅ That link's page opens once the server answers
- ✅ A full load that gets a 502 opens the offline page
- ✅ That page opens once the server answers

</details>

<details><summary><b>Tabs, sheets, Back and a lost server · Android emulator</b> ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
</table>

- ✅ The first tab opens, without a Back
- ✅ A tab opens its page as an Inertia visit
- ✅ A page below a tab's own keeps the tab selected
- ✅ Another tab opens its own page
- ✅ A tab returns to the page it last showed, for a guest too
- ✅ The selected tab goes back to its own page
- ✅ The selected tab reloads its own page
- ✅ A second page opens in the tab
- ✅ Another tab opens over two pages
- ✅ The tab returns to its second page
- ✅ Back stays in the tab after a tab switch
- ✅ Back ends at the tab's own page, which has no Back
- ✅ The header's Back returns to the list
- ✅ Android's Back on another tab's own page opens the first tab
- ✅ The last note of the list opens
- ✅ Back returns to the list at its scroll position
- ✅ Three filter values replace each other
- ✅ One Back after three filter values returns to the list
- ✅ An open sheet hides the header and tab bar from screen readers
- ✅ A second page opens in the sheet
- ✅ Close leaves a sheet of two pages for the page under it
- ✅ Android's Back in a sheet goes one page back
- ✅ Android's Back on a sheet's first page closes it
- ✅ A form's redirect closes the sheet and opens under it
- ✅ Back from there returns to the list, not to the sheet
- ✅ The page's Save button in the sheet's bar sends the form, and goes with the sheet
- ✅ Pulling down reloads the page
- ✅ A page under no tab hides the tab bar
- ✅ Pulling down does nothing where a rule turns it off
- ✅ Back returns from it to the tab
- ✅ The header's first button acts
- ✅ The header's second button, with an icon, acts
- ✅ The third button acts from the menu
- ✅ The page's own menu item acts
- ✅ The app's own menu item follows the page's, and the next page drops the buttons
- ✅ A filter button in the header acts
- ✅ The filter button stays after the query changes
- ✅ The next page drops the filter button
- ✅ Back asks a page with an onBack handler, and stays
- ✅ The tab leaves that page
- ✅ The login page is under no tab
- ✅ Ada signs in
- ✅ Ada opens her Account tab
- ✅ Ada opens a page below the Account tab's own
- ✅ Ada logs out
- ✅ Grace signs in
- ✅ A tab opens its own page for the next user, not the last user's
- ✅ No session cookie in the device log
- ✅ A page that throws shows the error screen
- ✅ Try again loads the page again
- ✅ The Home tab opens its page from the error screen
- ✅ Without its server, the app opens on the offline page
- ✅ A tab tapped on the offline page opens once the server answers
- ✅ The list opens
- ✅ A link without a server opens the offline page, and keeps the tab
- ✅ The link's page opens once the server answers
- ✅ The first tab opens its own page after that
- ✅ A refresh without a server keeps the page and its text
- ✅ A form without a server keeps the page and its text
- ✅ A form that gets no answer keeps the page and its text
- ✅ The form fails when the server goes away
- ✅ A form that gets a 502 keeps the page and its text
- ✅ The form goes through once the server answers
- ✅ A link that gets a 502 opens the offline page
- ✅ That link's page opens once the server answers
- ✅ A full load that gets a 502 opens the offline page
- ✅ That page opens once the server answers

</details>

<details><summary><b>Tabs, sheets, Back and a lost server · Linux desktop</b> ✅</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
</table>

- ✅ A page that throws shows the error screen
- ✅ Try again loads the page again
- ✅ Home on the error screen opens the first page
- ✅ Without its server, the app opens on the offline page
- ✅ The first page opens once the server answers
- ✅ The list opens
- ✅ A link without a server opens the offline page, and keeps the tab
- ✅ The link's page opens once the server answers
- ✅ A refresh without a server keeps the page and its text
- ✅ A form without a server keeps the page and its text
- ✅ A form without a server says so
- ✅ A form that gets no answer says that it is still sending
- ✅ A form that gets no answer keeps the page and its text
- ✅ The form fails when the server goes away
- ✅ A form that gets a 502 keeps the page and its text
- ✅ A form that gets a 502 says so
- ✅ The form goes through once the server answers
- ✅ A link that gets a 502 opens the offline page
- ✅ That link's page opens once the server answers

</details>

To make this run's screenshots the new references, run `tests/visual/accept 51763706448` and commit the images.
