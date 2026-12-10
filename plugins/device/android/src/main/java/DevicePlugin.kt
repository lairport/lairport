package app.lairport.device

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.provider.Settings
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.io.File
import java.util.UUID

@InvokeArg
class FlashlightArgs {
    var on: Boolean = false
}

@TauriPlugin
class DevicePlugin(private val activity: Activity) : Plugin(activity) {
    /**
     * A random ID made on first use. It lives in the no-backup folder, so a reinstall, or a new
     * phone restored from a backup, gets a new one.
     */
    @Command
    fun installId(invoke: Invoke) {
        val file = File(activity.noBackupFilesDir, "lairport-install-id")
        val id = synchronized(DevicePlugin::class.java) {
            file.takeIf { it.exists() }?.readText()?.trim()?.takeIf { it.isNotEmpty() }
                ?: UUID.randomUUID().toString().also { file.writeText(it) }
        }
        invoke.resolve(JSObject().put("id", id))
    }

    @Command
    fun model(invoke: Invoke) {
        val emulator = Build.FINGERPRINT.startsWith("generic") || Build.HARDWARE.contains("ranchu") ||
            Build.HARDWARE.contains("goldfish") || Build.PRODUCT.contains("sdk")
        invoke.resolve(
            JSObject()
                .put("manufacturer", Build.MANUFACTURER.replaceFirstChar { it.uppercase() })
                .put("model", Build.MODEL)
                .put("simulator", emulator)
        )
    }

    /** The battery's last broadcast, which Android keeps, so no receiver is left registered. */
    @Command
    fun battery(invoke: Invoke) {
        val status = activity.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = status?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = status?.getIntExtra(BatteryManager.EXTRA_SCALE, -1) ?: -1
        val state = status?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val result = JSObject()
            .put("charging", state == BatteryManager.BATTERY_STATUS_CHARGING || state == BatteryManager.BATTERY_STATUS_FULL)
        if (level >= 0 && scale > 0) result.put("level", level.toDouble() / scale) else result.put("level", JSONObject.NULL)
        invoke.resolve(result)
    }

    /** Turns the back camera's flash on or off; needs no camera permission. */
    @Command
    fun flashlight(invoke: Invoke) {
        val args = invoke.parseArgs(FlashlightArgs::class.java)
        val cameras = activity.getSystemService(Context.CAMERA_SERVICE) as CameraManager
        val camera = try {
            cameras.cameraIdList.firstOrNull {
                cameras.getCameraCharacteristics(it).get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true
            }
        } catch (error: Exception) {
            null
        }
        if (camera == null) {
            invoke.resolve(JSObject().put("available", false))
            return
        }
        try {
            cameras.setTorchMode(camera, args.on)
            invoke.resolve(JSObject().put("available", true))
        } catch (error: Exception) {
            // Another app, or this app's own camera, is using the flash.
            invoke.reject("The flashlight could not turn ${if (args.on) "on" else "off"}: ${error.message}")
        }
    }

    @Command
    fun openSettings(invoke: Invoke) {
        val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null))
        activity.startActivity(intent)
        invoke.resolve()
    }
}
