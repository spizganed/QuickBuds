package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.TouchLock
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.widget.WidgetActionReceiver
import com.spizganed.quickbuds.widget.WidgetStateStore

/**
 * Earbud controls — bind a gesture to an action, per bud.
 *
 * LAYOUT, top to bottom (as specified):
 *   1. the selected bud's icon
 *   2. a Left / Right selector — the two buds are configured separately, because
 *      they can be bound to different actions
 *   3. "When not on call", then one row per gesture
 *   4. "When on call", two rows (double tap / long hold), see
 *      [OnCallGesture]. UNLIKE EVERYTHING ABOVE, this section has no Left/Right
 *      reach: it is one shared setting for both buds (confirmed), so the
 *      side selector at the top does not affect it.
 *
 * Tapping a gesture row opens a bottom dialog listing the actions that gesture
 * may be bound to. Tap-and-hold accepts MORE THAN ONE, which makes the gesture
 * cycle through them on each use; every other gesture takes exactly one. The
 * on-call rows are a plain two-item None/action dialog — see [showOnCallDialog].
 *
 * THE SELECTIONS ARE WRITTEN TO THE BUDS. Each save sends a `0x0401` key-function
 * write through `BudsConnectionManager.writeGestureBinding` to the Rust core, which reads the
 * table back and diffs it, because a wrong command number fails in complete silence. The
 * `function` bytes in [GestureAction] are MEASURED, not guessed — see [GestureConfig]
 * and OPPO-PROTOCOL.md §15. The on-call writes ([OnCallGesture]) send a single small entry
 * through `BudsConnectionManager.sendOnCall()` instead of a full-table rewrite.
 */
class GestureActivity : Activity() {

    private var side: GestureSide = GestureSide.LEFT
    /** The model's rows and options, read on every render (a model pick can change it). */
    private lateinit var model: GestureModel

    private lateinit var btnLeft: Button
    private lateinit var btnRight: Button
    private lateinit var sideSeg: AncSegmentedView
    private val glass get() = ThemeRes.glass(this) && !ThemeRes.nothing(this)
    private lateinit var sideRow: View
    private lateinit var lockCard: LinearLayout
    private lateinit var lockSwitch: android.widget.Switch
    private lateinit var gestureList: LinearLayout
    private lateinit var onCallList: LinearLayout
    private lateinit var onCallLabel: View

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before super.onCreate — see ThemeRes.select.
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)

        val dp = { v: Float -> ThemeRes.dp(this, v) }
        val root = SettingRowFactory.screen(this)

        root.addView(SettingRowFactory.title(this, R.string.gesture_title))

        // --- 2. Left / Right selector ---
        //
        // Two equal buttons rather than a segmented control: the project has no
        // segmented widget and the chip drawables already exist, so this matches
        // the Dev Tools tab row exactly. Selection is shown by the active chip
        // drawable, the same language updateTabButtons() uses.
        val sideRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }

        btnLeft = sideButton(R.string.gesture_bud_left) { selectSide(GestureSide.LEFT) }
        btnRight = sideButton(R.string.gesture_bud_right) { selectSide(GestureSide.RIGHT) }
        if (glass) {
            // Glass: the two buds as icons in a compact selector.
            sideSeg = AncSegmentedView(this, listOf("", ""), listOf(R.drawable.ic_bud_left, R.drawable.ic_bud_right)).apply {
                selected = if (side == GestureSide.LEFT) 0 else 1
                contentDescription = getString(R.string.gesture_bud_left) + ", " + getString(R.string.gesture_bud_right)
                onSegmentTapped = { selectSide(if (it == 0) GestureSide.LEFT else GestureSide.RIGHT) }
            }
            sideRow.addView(sideSeg, LinearLayout.LayoutParams(dp(170f), LinearLayout.LayoutParams.WRAP_CONTENT))
        } else {
            sideRow.addView(btnLeft)
            sideRow.addView(btnRight)
        }
        root.addView(sideRow)
        this.sideRow = sideRow

        // --- 3. Gesture list ---
        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f
            )
        }

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        lockSwitch = SettingRowFactory.buildSwitch(this, TouchLock.isOn(this))
        lockSwitch.setOnCheckedChangeListener { _, on ->
            if (on != TouchLock.isOn(this)) sendBroadcast(Intent(this, WidgetActionReceiver::class.java).setAction(WidgetActions.ACTION_TOUCH_LOCK))
        }
        lockCard = SettingRowFactory.card(this).apply {
            (layoutParams as? LinearLayout.LayoutParams ?: LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
                .also { it.topMargin = dp(16f); layoutParams = it }
        }
        lockCard.addView(SettingRowFactory.build(this, R.drawable.ic_gesture, R.string.sc_touch_lock_title,
            R.string.sc_touch_lock_sub, lockSwitch) { lockSwitch.performClick() })
        column.addView(lockCard)

        column.addView(SettingRowFactory.sectionLabel(this, R.string.gesture_section_not_in_call))

        gestureList = SettingRowFactory.card(this)
        column.addView(gestureList)

        // --- On-call gestures, BELOW the normal list ---
        //
        // No Left/Right selector reads into this card:
        // these two rows are ONE shared setting for both buds, unlike everything above.
        // See OPPO-PROTOCOL.md §15 and [OnCallGesture].
        onCallLabel = SettingRowFactory.sectionLabel(this, R.string.gesture_section_on_call)
        column.addView(onCallLabel)

        onCallList = SettingRowFactory.card(this)
        column.addView(onCallList)

        // The status note. Deliberately below the list and in secondary colour: it
        // is information, not an error state, and it must not look like a warning
        // that something failed. It states what actually happens now — a write to the
        // buds, read back to confirm — rather than the old "phone only", which the
        // measured enum made untrue.
        column.addView(TextView(this).apply {
            setText(R.string.gesture_write_note)
            setTextColor(ThemeRes.color(this@GestureActivity, R.attr.appColorTextSecondary))
            textSize = 12f
            setPadding(dp(4f), dp(16f), dp(4f), dp(8f))
        })

        scroll.addView(column)
        root.addView(scroll)

        setContentView(root)
        // No render() here: onResume() always follows onCreate() in the Activity lifecycle and
        // does it below — calling it twice on first open would be redundant.
    }

    /**
     * Repaints on every return to this screen, not just on create. The
     * local record this screen reads ([GestureConfigStore]/[OnCallConfigStore]) is kept in
     * sync with the buds' own table on every connect (the Rust core reads `0x8108`/`0x010C` and
     * `BudsConnectionManager` applies the state), but only `onResume` — never `onCreate` alone — catches a sync that
     * happened while this Activity was merely backgrounded (e.g. a reconnect while the user was
     * on another screen), since Android does not recreate an Activity just for that.
     */
    override fun onResume() {
        super.onResume()
        lockSwitch.isChecked = TouchLock.isOn(this)
        render()
    }

    /** A Left/Right chip. Equal width via weight, so neither label can clip. */
    private fun sideButton(labelRes: Int, onClick: () -> Unit): Button {
        val dp = { v: Float -> ThemeRes.dp(this, v) }
        return Button(this).apply {
            setText(labelRes)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                .apply { val m = dp(if (ThemeRes.material(this@GestureActivity)) 2f else 4f); marginStart = m; marginEnd = m }
            minWidth = 0
            minHeight = dp(42f)
            textSize = 13f
            typeface = ThemeRes.bold(context)
            setOnClickListener { onClick() }
        }
    }

    private fun selectSide(newSide: GestureSide) {
        side = newSide
        render()
    }

    /**
     * Sends ONE gesture's new binding to the buds.
     *
     * Goes through BudsService rather than binding it here, which is the same pattern
     * Dev Tools uses for Reconnect/Disconnect: the service already owns the connection
     * and the manager, and an Activity that bound the service itself would need its own
     * lifecycle handling for no gain.
     *
     * This is fire-and-forget on purpose. The write is confirmed by the Rust core re-reading
     * the table and `BudsConnectionManager` logging the resulting diff (`KEYFN DIFF:`), not by a callback into
     * this screen — the write crosses a socket to a device that may be asleep, and a UI
     * that waited for it would either lie about success or stall. If no table has been read
     * yet the manager REFUSES the write and says so in the log, rather than inventing the
     * other entries; that refusal is deliberate, not a silent no-op.
     *
     * WHICH BUTTON GROUPS ARE WRITTEN is NOT decided here or in [Gesture]. The Rust core reads
     * the buds' own table and writes every slot that bud actually has for this action, which
     * is the only rule that survives what the hardware does: slide has been seen inside
     * `btn 0x01` on one bud and split across `btn 0x02`/`0x03` on the other, in the SAME
     * capture. Both a hardcoded `0x01` and a hardcoded `0x02,0x03` are wrong half the time,
     * and each failure is silent — which is exactly how slide looked "broken but sometimes
     * working" for a session. See `BudsConnectionManager.writeGestureBinding()` and the core driver.
     *
     * THE HOLD'S EMPTY CASE SENDS NOTHING AT ALL, and that is deliberate too. Measured on
     * the device: clearing the hold's function byte to `0x00` does NOT stop the ANC cycle —
     * the very next long press still changed the noise mode. So writing `0x00` cannot turn
     * the gesture off; all it does is make the buds' stored table disagree with what the
     * gesture actually does. Sending nothing keeps the table honest. The mask write below
     * could in principle be sent with an empty mask, but that value has never been tried on
     * the device — only ADDING a bit to a non-empty mask is `[CAPTURE]`-confirmed
     * (OPPO-PROTOCOL.md §14) — so an empty selection sends neither write rather than guessing what
     * an all-zero mask does.
     *
     * THE HOLD'S NON-EMPTY CASE SENDS THREE WRITES, ON PURPOSE. The key-function write binds the
     * gesture to "cycles ANC" at all — sent for BOTH [GestureSide.LEFT] and [GestureSide.RIGHT],
     * unlike every other gesture, because the hold is a SHARED control
     * (OPPO-PROTOCOL.md §14, "The hold's ANC cycle") and every capture has shown both buds' key-function slots holding the same
     * `fn`. Writing only the currently-selected side would leave the OTHER bud's table entry
     * disagreeing with what the cycle actually does on it. A third write, to
     * [BudsService.ACTION_SET_HOLD_MODES], carries WHICH modes are in the cycle
     * ([GestureModel.holdMask], `0x0404` action `02`, `[CAPTURE]` 2026-09-22) — that
     * command has no per-side concept at all, so there is only ever one of it. Three separate
     * commands, kept separate here too, so a failure in any one is attributable — see
     * [GestureConfigStore] and OPPO-PROTOCOL.md §14.
     */
    private fun writeToBuds(gesture: Gesture, actions: List<GestureAction>) {
        if (gesture == Gesture.TAP_HOLD && actions.isEmpty()) {
            // Nothing to send: `0x00` does not disable the cycle, so writing it would only
            // corrupt the table's description of a gesture that still works.
            return
        }

        // A per-bud hold (GestureModel.perBudHold) is written to the selected bud only.
        val sides = if (gesture == Gesture.TAP_HOLD && !model.perBudHold) GestureSide.values().toList() else listOf(side)
        for (s in sides) {
            val intent = Intent(this, BudsService::class.java).apply {
                action = BudsService.ACTION_SET_GESTURE
                putExtra(BudsService.EXTRA_GESTURE_DEVICE, s.deviceType)
                putExtra(BudsService.EXTRA_GESTURE_ACTION, gesture.keyFnAction)
                putExtra(BudsService.EXTRA_GESTURE_FUNCTION, model.functionByteFor(actions))
            }
            startService(intent)
        }

        // Only the noise cycle has a mask; a per-bud hold's other choices are the key function alone.
        if (gesture == Gesture.TAP_HOLD && actions.any { it.holdModeType >= 0 }) {
            val levelBit = AncModes.of(this).bit(WidgetStateStore.read(this).ancMode)
            val maskIntent = Intent(this, BudsService::class.java).apply {
                action = BudsService.ACTION_SET_HOLD_MODES
                putExtra(BudsService.EXTRA_HOLD_MASK, model.holdMask(actions, levelBit))
                putExtra(BudsService.EXTRA_HOLD_TYPE, model.holdType(side))
            }
            startService(maskIntent)
        }
    }

    /**
     * Repaints the whole screen for the current side.
     *
     * Called on create and on every side switch. Rebuilding rather than mutating
     * in place keeps the two buds' states from bleeding into each other — the
     * whole reason the selector exists is that they differ.
     */
    private fun render() {
        model = GestureModel.of(this)
        lockCard.visibility = if (WidgetStateStore.read(this).connected && TouchLock.available(model)) View.VISIBLE else View.GONE
        // A neckband has one button, written as the left bud (`dev 01`).
        if (model.oneButton) side = GestureSide.LEFT
        sideRow.visibility = if (model.oneButton) View.GONE else View.VISIBLE

        if (glass) sideSeg.selected = if (side == GestureSide.LEFT) 0 else 1
        else {
            paintSideButton(btnLeft, side == GestureSide.LEFT)
            paintSideButton(btnRight, side == GestureSide.RIGHT)
        }

        gestureList.removeAllViews()
        for ((index, gesture) in model.rows.keys.withIndex()) {
            if (index > 0) gestureList.addView(SettingRowFactory.buildDivider(this))
            gestureList.addView(buildGestureRow(gesture))
        }
        if (model.bothHold) {
            gestureList.addView(SettingRowFactory.buildDivider(this))
            gestureList.addView(buildOnCallRow(OnCallGesture.BOTH_HOLD))
        }

        // Rebuilt on every render() too, same as gestureList above, even though it does
        // not depend on `side` — one repaint path is simpler than tracking which parts of
        // the screen a side switch actually touches.
        onCallList.removeAllViews()
        onCallLabel.visibility = if (model.onCall.isEmpty()) View.GONE else View.VISIBLE
        onCallList.visibility = onCallLabel.visibility
        for ((index, gesture) in model.onCall.withIndex()) {
            if (index > 0) onCallList.addView(SettingRowFactory.buildDivider(this))
            onCallList.addView(buildOnCallRow(gesture))
        }
    }

    private fun paintSideButton(button: Button, active: Boolean) {
        // The chosen side is an outline, like every other selection.
        val accent = ThemeRes.color(this, R.attr.appColorAccent)
        // Glass: the control is glass; the chosen side is lit, its label white.
        if (ThemeRes.glass(this)) {
            button.background = ThemeRes.GlassDrawable(this, ThemeRes.FULL, selected = active, strong = active)
            button.foreground = null
            button.setTextColor(if (active) android.graphics.Color.WHITE else ThemeRes.color(this, R.attr.appColorTextSecondary))
            return
        }
        // Material: 12dp tiles, the chosen side filled, as the Style picker.
        if (ThemeRes.material(this)) {
            button.background = if (active) ThemeRes.shape(this, accent, null, 12f) else ThemeRes.card(this, 12f)
            button.foreground = null
            button.setTextColor(if (active) ThemeRes.onFill(this) else ThemeRes.color(this, R.attr.appColorTextPrimary))
            return
        }
        button.background = ThemeRes.chip(this, false)
        button.foreground = if (active) ThemeRes.selectedBorder(this, accent, 10f) else null
        button.setTextColor(if (active) accent else ThemeRes.color(this, R.attr.appColorTextPrimary))
    }

    /**
     * One gesture row: name on the left, current binding on the right, chevron.
     *
     * Reuses SettingRowFactory so a row looks identical to the main screen's rows: same
     * 62dp height (56dp in Material), same 16dp inset, same chevron. A second row style would
     * be a second thing to keep in sync.
     */
    private fun buildGestureRow(gesture: Gesture): View {
        val current = GestureConfigStore.load(this, side, gesture)
        // "Open app" names its app: "Open Spotify".
        val app = AssistantGesture.app(this, side, gesture)?.let { AssistantGesture.label(this, it) }
        val summary = if (current == listOf(GestureAction.OPEN_APP) && app != null) getString(R.string.gesture_open_app_named, app)
            else GestureConfigStore.describe(this, current)


        // NO SUBTITLE, on any gesture row.
        //
        // The hold row used to carry "cycles through the actions you pick". It was
        // removed because it made that row TALLER than the others and pushed the
        // binding value onto an extra line — so the row grew to fit its own
        // explanation and stood out as a different size. The behaviour is
        // discoverable without it (the rule explains itself when it is broken), and
        // every row now has the same shape.
        val row = SettingRowFactory.build(
            this,
            iconFor(gesture),
            gesture.labelRes,
            0,
            SettingRowFactory.buildChevron(this),
            SettingRowFactory.buildValue(this, summary)
        ) { showActionDialog(gesture) }

        return row
    }

    /**
     * The app picker of "Open app": the launchable apps, the gesture's app lit. A tap saves the app, sets the gesture
     * and closes. The note says how Android must route the command to QuickBuds.
     */
    private fun showAppPicker(gesture: Gesture) {
        val current = AssistantGesture.app(this, side, gesture)
        val sheet = BottomSheetDialog(this)
        sheet.title(getString(R.string.gesture_action_open_app))
            .message(getString(R.string.open_app_hint))
            .items(AssistantGesture.launchableApps(this).map { (pkg, label) ->
                BottomSheetDialog.Item(label, selected = pkg == current, onClick = {
                    AssistantGesture.setApp(this, side, gesture, pkg)
                    GestureConfigStore.save(this, side, gesture, listOf(GestureAction.OPEN_APP))
                    writeToBuds(gesture, listOf(GestureAction.OPEN_APP))
                    render()
                })
            })
            .cancel(getString(R.string.dialog_cancel)) { sheet.close() }
        sheet.show()
    }

    /**
     * One on-call row. Same [SettingRowFactory] shape as [buildGestureRow] so the section
     * does not look like a second, different screen — but the value shown and the dialog
     * behind it are a plain on/off, not a multi-option picker, because that is all HeyMelody
     * itself offers here (OPPO-PROTOCOL.md §15).
     */
    private fun buildOnCallRow(gesture: OnCallGesture): View {
        val enabled = OnCallConfigStore.isEnabled(this, gesture)
        val summary = getString(if (enabled) gesture.enabledLabelRes else R.string.gesture_action_none)


        return SettingRowFactory.build(
            this,
            when (gesture) {
                OnCallGesture.SINGLE_TAP -> R.drawable.ic_tap_single
                OnCallGesture.DOUBLE_TAP, OnCallGesture.DOUBLE_TAP_DECLINE -> R.drawable.ic_tap_double
                OnCallGesture.LONG_HOLD, OnCallGesture.BOTH_HOLD -> R.drawable.ic_hold
            },
            gesture.rowLabelRes,
            0,
            SettingRowFactory.buildChevron(this),
            SettingRowFactory.buildValue(this, summary)
        ) { showOnCallDialog(gesture) }
    }

    /**
     * A single-choice dialog with Done and Cancel: a tap only moves the lit row; [onDone] gets the chosen index on Done
     * (never when no row is lit, or when it is unchanged and [always] is false), Cancel and a tap outside change nothing.
     */
    private fun choose(title: String, labels: List<String>, current: Int, always: Boolean = false, onDone: (Int) -> Unit) {
        var pick = current
        val sheet = BottomSheetDialog(this)
        fun refresh() { sheet.items(labels.mapIndexed { i, l ->
            BottomSheetDialog.Item(l, selected = i == pick, onClick = { pick = i; refresh() })
        }) }
        sheet.title(title)
            .dismissOnSelect(false)
            .confirm(getString(R.string.gesture_done)) { sheet.close(); if (pick >= 0 && (always || pick != current)) onDone(pick) }
            .cancel(getString(R.string.dialog_cancel)) { sheet.close() }
        refresh()
        sheet.show()
    }

    /** Two-item sheet (None / the one action HeyMelody offers this row), single-select. */
    private fun showOnCallDialog(gesture: OnCallGesture) {
        val enabled = OnCallConfigStore.isEnabled(this, gesture)
        choose(getString(gesture.rowLabelRes), listOf(getString(R.string.gesture_action_none), getString(gesture.enabledLabelRes)), if (enabled) 1 else 0) {
            setOnCall(gesture, it == 1)
        }
    }

    /**
     * Persists and sends ONE on-call row. Same fire-and-forget shape as [writeToBuds]: the
     * service re-reads `0x8108` and logs the diff, this screen does not wait on it.
     */
    private fun setOnCall(gesture: OnCallGesture, enabled: Boolean) {
        OnCallConfigStore.setEnabled(this, gesture, enabled)
        val intent = Intent(this, BudsService::class.java).apply {
            action = BudsService.ACTION_SET_ON_CALL
            putExtra(BudsService.EXTRA_ON_CALL_ROW, gesture.serviceRow)
            putExtra(BudsService.EXTRA_ON_CALL_ENABLED, enabled)
        }
        startService(intent)
        render()
    }

    /**
     * Icon per gesture. Slide and hold still borrow existing drawables.
     *
     * One dot per tap — the same dot, so the three still read as
     * variants of one gesture.
     */
    private fun iconFor(gesture: Gesture): Int = when (gesture) {
        Gesture.SINGLE_TAP -> R.drawable.ic_tap_single
        Gesture.DOUBLE_TAP -> R.drawable.ic_tap_double
        Gesture.TRIPLE_TAP -> R.drawable.ic_tap_triple
        Gesture.SLIDE -> R.drawable.ic_slide
        Gesture.LONG_PRESS, Gesture.EXTRA_LONG_PRESS, Gesture.TAP_HOLD -> R.drawable.ic_hold
    }

    /**
     * Bottom sheet listing the actions this gesture may take.
     *
     * SINGLE-SELECT gestures commit on tap and the sheet closes. TAP-AND-HOLD is
     * multi-select ([dismissOnSelect] false): tapping toggles and the sheet stays
     * open with a Done button, because "add or remove several" cannot work if the
     * first tap dismisses it.
     *
     * THE TAP-AND-HOLD RULE — at least one — matches HeyMelody (screenshot):
     * any single mode is allowed, the last ticked mode cannot be unticked,
     * and with exactly one ticked the sheet shows an info note that the hold will not
     * switch modes. Done with an empty selection (only reachable from a never-set hold)
     * just closes without writing.
     */
    private fun showActionDialog(gesture: Gesture, noiseModes: Boolean = false) {
        if (gesture == Gesture.TAP_HOLD && model.perBudHold && !noiseModes) {
            showHoldChoiceDialog()
            return
        }
        val options = model.rows[gesture].orEmpty()
        val selected = GestureConfigStore.load(this, side, gesture).toMutableList()

        if (!gesture.multiSelect) {
            val now = options.indexOfFirst { selected.contains(it) }
            // Done on "Open app" opens the app picker, also when it was already chosen (to change the app).
            choose(getString(gesture.labelRes), options.map { getString(it.labelRes) }, now, always = true) { i ->
                if (options[i] == GestureAction.OPEN_APP) { showAppPicker(gesture); return@choose }
                if (i == now) return@choose
                AssistantGesture.setApp(this, side, gesture, null)
                GestureConfigStore.save(this, side, gesture, listOf(options[i]))
                writeToBuds(gesture, listOf(options[i]))
                render()
            }
            return
        }

        // ONE sheet, updated in place. Toggling rebuilds only the rows and the
        // message, so the sheet does not stack or flicker on every tap.
        val working = options.filter { selected.contains(it) }.toMutableList()

        val sheet = BottomSheetDialog(this)
        sheet.title(getString(gesture.labelRes))
            .dismissOnSelect(false)
            .confirm(getString(R.string.gesture_done)) {
                // Below the model's minimum it closes without a write (only a never-set hold can be).
                if (working.size >= model.holdMin) {
                    // Persist in the declared order, not tap order, so the cycle is
                    // deterministic and matches the list the user just saw.
                    val ordered = options.filter { working.contains(it) }
                    GestureConfigStore.save(this, side, gesture, ordered)
                    writeToBuds(gesture, ordered)
                }
                sheet.close()
                render()
            }
            .cancel(getString(R.string.dialog_cancel)) { sheet.close() }

        fun refresh() {
            sheet.items(options.map { action ->
                BottomSheetDialog.Item(
                    label = getString(action.labelRes),
                    selected = working.contains(action),
                    onClick = {
                        // Never below the model's minimum (1 or 2, GestureModel.holdMin), as HeyMelody.
                        if (working.contains(action)) { if (working.size > model.holdMin) working.remove(action) }
                        else working.add(action)
                        refresh()
                    }
                )
            })
            sheet.message(if (working.size == 1 && model.holdMin == 1) getString(R.string.gesture_hold_rule) else null)
        }

        refresh()
        sheet.show()
    }

    /**
     * A per-bud hold's first sheet: one choice among [GestureModel.holdChoices].
     * Noise control opens the mode sheet; the others commit here.
     */
    private fun showHoldChoiceDialog() {
        val current = GestureConfigStore.load(this, side, Gesture.TAP_HOLD)
        val noise = current.any { it.holdModeType >= 0 }
        // Null is the noise cycle. "Open app" follows Voice assistant, as on the other rows.
        val choices: List<GestureAction?> = model.holdChoices.flatMap { bit ->
            if (bit == GestureModel.HOLD_NOISE) listOf(null)
            else GestureAction.values().first { it.supportBit == bit }.let {
                if (it == GestureAction.VOICE_ASSISTANT) listOf(it, GestureAction.OPEN_APP) else listOf(it)
            }
        }
        choose(
            getString(Gesture.TAP_HOLD.labelRes),
            choices.map { a -> if (a == null) getString(R.string.anc_section) else getString(a.labelRes) },
            choices.indexOfFirst { a -> if (a == null) noise else current == listOf(a) },
            always = true
        ) { i ->
            val action = choices[i]
            // Noise control opens the mode dialog, "Open app" the app picker; the others commit here.
            when (action) {
                null -> showActionDialog(Gesture.TAP_HOLD, noiseModes = true)
                GestureAction.OPEN_APP -> showAppPicker(Gesture.TAP_HOLD)
                else -> {
                    AssistantGesture.setApp(this, side, Gesture.TAP_HOLD, null)
                    GestureConfigStore.save(this, side, Gesture.TAP_HOLD, listOf(action))
                    writeToBuds(Gesture.TAP_HOLD, listOf(action))
                    render()
                }
            }
        }
    }
}
