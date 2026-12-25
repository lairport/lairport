## 🛫 Screenshots: 5 of 9 screens and 18 server checks need a look

✅ 0 match · ❌ 0 differ · 🆕 4 new · ⚠️ 5 errors · ⛔ 0 did not run · 🗄️ 8 of 26 server checks pass · **[Open the gallery](https://lairport.github.io/lairport/runs/51795451037/)**

| Kit | iOS 16.4 simulator |
| --- | --- |
| Hybrid starter kit | 🆕 🆕 🆕 ⚠️ ⚠️ 🆕 ⚠️ ⚠️ |
| Native starter kit | ⚠️ |

<details open><summary><b>Hybrid starter kit · iOS 16.4 simulator</b> 🆕 🆕 🆕 ⚠️ ⚠️ 🆕 ⚠️ ⚠️</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>Log in</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/login.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, with the native header and tab bar</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/dashboard.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/settings.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard in dark mode</b><br>⚠️ Error<br><sub>Expected ^/dashboard$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/dashboard-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Appearance settings in dark mode</b><br>⚠️ Error<br><sub>Expected ^/settings/appearance$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/appearance-dark.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Safe areas</b><br>🆕 New, no reference yet</td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/insets.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Settings with a larger text size</b><br>⚠️ Error<br><sub>Expected ^/settings/profile$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/settings-large-text.png" width="150" alt="This run"></td><td>—</td></tr>
<tr><td><b>Dashboard, right to left</b><br>⚠️ Error<br><sub>Expected ^/dashboard$, but the app showed /login.</sub></td><td>—</td><td><img src="https://raw.githubusercontent.com/lairport/lairport/visual-checks/runs/51795451037/hybrid/ios-16.4/dashboard-rtl.png" width="150" alt="This run"></td><td>—</td></tr>
</table>

- ✅ A cold start asks for the first page once
- ✅ Registering creates the user on the server
- ✅ Saving the profile updates the user on the server
- ✅ Settings' Log out signs the app out
- ❌ The app stays signed in when it closes right after the login (expected `/dashboard`, got `/login`)
- ❌ The app stays signed in when an update is installed over it (expected `/dashboard`, got `/login`)
- ❌ A page whose script is gone is loaded in full, and shows the error screen (expected `/settings/appearance, the text Something went wrong, full loads: 1`, got `No button named Appearance on /login., /login, without the text Something went wrong, full loads: 0`)
- ❌ The Settings tab opens its own page from the error screen (expected `the control to answer`, got `No Settings to tap on the native screen: Error: No accessibility element matched --label 'Settings'. Make sure the app is on the expected screen, then run `axe describe-ui --udid <SIMULATOR_UDID>` and prefer --id when available.`)
- ❌ A page that fails on the server shows the Error page (expected `/settings/profile, the text Error 500, no frame, full loads: 0`, got `No button named Profile on /login., /login, without the text Error 500, no frame, full loads: 0`)
- ❌ Home on the Error page opens the dashboard (expected `/dashboard`, got `No button named Home on /login., /login`)
- ❌ The page fails again (expected `/settings/profile, the text Error 500`, got `No button named Profile on /login., /login, without the text Error 500`)
- ❌ Try again on the Error page opens the page once the server works (expected `/settings/profile, the text Update your name and email address, full loads: 1`, got `No button named Try again on /login., /login, without the text Update your name and email address, full loads: 0`)
- ❌ A form that gets a 500 keeps the page and its text (expected `/settings/profile, name holding Ada Byron, no frame`, got `No field named name on /login., /login, name holding nothing, no frame`)
- ❌ The form that got a 500 was sent once (expected `1 of PATCH /settings/profile`, got `0`)
- ❌ A form that gets a 502 keeps the page and its text (expected `/settings/profile, name holding Ada Byron, no frame`, got `No field named name on /login., /login, name holding nothing, no frame`)
- ❌ The form that got a 502 was sent once (expected `1 of PATCH /settings/profile`, got `0`)
- ❌ A page that gets a proxy's 502 opens the offline page (expected `no page of the server's`, got `No button named Profile on /login., /login`)
- ❌ That page opens once the server answers (expected `/settings/profile, the text Update your name and email address, no frame, full loads: 1`, got `/login, without the text Update your name and email address, no frame, full loads: 0`)
- ✅ The app's own pages can call native code
- ✅ A page on another origin cannot call native code
- ✅ 100vh is the window height, not 0
- ❌ A deep link opens its page with its query, once (expected `/dashboard?tab=links, loaded once`, got `/login, loaded 0 times`)
- ❌ A deep link that starts the app opens its page with its query, once (expected `/settings/profile?from=link, loaded once`, got `/login, loaded 0 times`)
- ❌ The page's text follows the phone's text size (expected `a word at least 1.15 times as wide as 53`, got `44`)
- ✅ No session or CSRF cookie in the device log
- ❌ Deleting the account removes the user on the server (expected `0`, got `1`)

</details>

<details open><summary><b>Native starter kit · iOS 16.4 simulator</b> ⚠️</summary>

<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>
<tr><td><b>The check</b><br>⚠️ Error<br><sub>The app never loaded a page; see the platform log in the artifact.</sub></td><td>—</td><td>—</td><td>—</td></tr>
</table>


</details>

To make this run's screenshots the new references, run `tests/visual/accept 51795451037` and commit the images.
