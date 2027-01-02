package com.spizganed.quickbuds.bluetooth

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.content.Context
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.Brand
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * Which paired device is "the buds": the paired device named like the model picked by hand, else earbuds
 * that are connected now, else the address saved last (the buds whose audio connected most recently, see
 * [KeepAliveReceiver]), else the first bonded earbuds. Earbuds ([isBuds]): a bonded device that offers one
 * of the OPPO SPP UUIDs, carries a model name from `models.json`, or is a Soundcore device
 * ([Brand.detect]) with the name of a known Soundcore model.
 *
 * Connected earbuds come before the saved address: with two pairs paired, the saved address can name the
 * pair in its case while the other pair plays audio.
 */
@SuppressLint("MissingPermission")
object BudsDevice {

    private const val KEY_ADDRESS = "budsAddress"

    fun isBuds(context: Context, device: BluetoothDevice): Boolean = runCatching {
        val uuids = device.uuids?.map { it.uuid.toString() }.orEmpty()
        when (Brand.detect(uuids, device.name)) {
            Brand.OPPO -> true
            Brand.SOUNDCORE -> soundcoreModel(context, device.name)
            null -> ModelCatalog.all(context).any { it.name == device.name }
        }
    }.getOrDefault(false)

    /**
     * A Soundcore device counts as the buds only with the name of a model the driver knows (`soundcore` in
     * models.json, "soundcore Liberty 5" matches "Soundcore Liberty 5"). Other Soundcore devices (speakers,
     * unsupported earbuds) stay out of the auto-connect.
     */
    private fun soundcoreModel(context: Context, name: String?): Boolean {
        val n = name?.trim()?.lowercase() ?: return false
        return ModelCatalog.soundcore(context).any { (_, m) -> n == m.lowercase() || n.endsWith(m.lowercase().removePrefix("soundcore ")) }
    }

    fun remember(context: Context, device: BluetoothDevice) {
        prefs(context).edit().putString(KEY_ADDRESS, device.address).apply()
    }

    // ponytail: with several matching buds and none saved yet, the first bonded match wins; add a
    // picker if users report it (the audio-connect broadcast normally saves the right one first).
    fun find(context: Context): BluetoothDevice? {
        val bonded = runCatching {
            context.getSystemService(BluetoothManager::class.java)?.adapter?.bondedDevices
        }.getOrNull().orEmpty()
        val saved = prefs(context).getString(KEY_ADDRESS, null)
        // A model picked by hand names the buds the person means, whichever buds connected for audio last.
        val picked = ModelCatalog.manual(context)?.let { id -> ModelCatalog.all(context).firstOrNull { it.id == id }?.name }
        picked?.let { name -> bonded.firstOrNull { it.name == name } }?.let { return it.also { d -> remember(context, d) } }
        val buds = bonded.filter { isBuds(context, it) }
        val device = pick(buds.map { Candidate(it.address, connected(it)) }, saved)
            ?.let { a -> buds.first { it.address == a } }
            ?: bonded.firstOrNull { it.address == saved }
        if (device != null && device.address != saved) remember(context, device)
        return device
    }

    /** A paired earbuds device: its address, and whether it is connected now. */
    data class Candidate(val address: String, val connected: Boolean)

    /** The address of the buds among [buds]: a connected one (the saved one first), else the saved one, else the first. */
    fun pick(buds: List<Candidate>, saved: String?): String? {
        val connected = buds.filter { it.connected }
        return (connected.firstOrNull { it.address == saved } ?: connected.firstOrNull()
            ?: buds.firstOrNull { it.address == saved } ?: buds.firstOrNull())?.address
    }

    /** The ACL link is up. A hidden API: reflection, false when it fails. */
    private fun connected(d: BluetoothDevice): Boolean = try {
        d.javaClass.getMethod("isConnected").invoke(d) as Boolean
    } catch (_: Exception) { false }

    /** The phone has a Bluetooth link to paired earbuds. */
    fun systemConnected(context: Context): Boolean = candidates(context).any { connected(it) }

    /** The paired devices that look like OPPO, OnePlus, realme or Soundcore earbuds, for the setup guide's picker. */
    fun candidates(context: Context): List<BluetoothDevice> = runCatching {
        context.getSystemService(BluetoothManager::class.java)?.adapter?.bondedDevices.orEmpty().filter { isBuds(context, it) }
    }.getOrDefault(emptyList())

    /** The address of the earbuds in use, or null before one was picked or found. */
    fun savedAddress(context: Context): String? = prefs(context).getString(KEY_ADDRESS, null)

    private fun prefs(context: Context) = context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
}
