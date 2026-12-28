import QtQuick
import Serenity

/* Wheel and touchpad scrolling: a good distance for each notch, and a smooth way there. */
WheelHandler {
    id: glide
    property Flickable view
    property bool sideways: false
    property real goal: 0
    property real last: 0
    property bool going: false
    readonly property real least: sideways ? view.originX - view.leftMargin : view.originY - view.topMargin
    readonly property real most: Math.max(least, sideways ? view.originX + view.contentWidth + view.rightMargin - view.width : view.originY + view.contentHeight + view.bottomMargin - view.height)
    readonly property real at: sideways ? view.contentX : view.contentY
    target: null
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
    onWheel: event => {
        const turn = event.angleDelta.y || event.angleDelta.x, pixels = event.pixelDelta.y || event.pixelDelta.x
        const notch = Math.max(120, Math.min(300, 0.18 * (sideways ? view.width / 2 : view.height)))
        const by = Core.fromTouchpad() ? pixels * 1.5 : turn / 120 * notch
        // Turning the other way starts from here instead of undoing what's left first.
        const from = going && (goal - at) * -by > 0 ? goal : at
        goal = Math.max(least, Math.min(most, from - by))
        if (!going) { view.cancelFlick(); last = at; going = true }
    }
    property FrameAnimation steps: FrameAnimation {
        running: glide.going
        onTriggered: {
            // Someone took the scroll bar, or the page moved by itself.
            if (Math.abs(glide.at - glide.last) > 2) return glide.going = false
            const goal = Math.max(glide.least, Math.min(glide.most, glide.goal)), left = goal - glide.at
            const next = Math.abs(left) < 0.5 ? goal : glide.at + left * (1 - Math.exp(-15 * Math.min(frameTime, 0.05)))
            if (glide.sideways) glide.view.contentX = next; else glide.view.contentY = next
            glide.last = next
            if (next === goal) glide.going = false
        }
    }
}
