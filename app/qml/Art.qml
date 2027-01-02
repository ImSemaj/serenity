import QtQuick

/* A picture at the size it's shown. What's on screen stays until the next one is ready, so a new size or a new picture never leaves a gap. */
Item {
    id: art
    property string source
    property real wanted: width
    property real radius: 0
    property real aim: 0.25
    property real zoom: 1
    readonly property bool ready: front.status === Image.Ready
    // Rounded to steps, so a resized window reuses pictures it already has.
    readonly property int needed: Math.ceil(wanted * Screen.devicePixelRatio / 160) * 160
    property Image front: first
    property string current
    property int pixels: 0
    property bool fades: false

    function look() {
        if (!source) { current = ""; pixels = 0; fades = false; first.source = second.source = ""; return }
        if (needed <= 0) return
        if (source !== current) { current = source; pixels = needed; load() }
        // A smaller place can use the picture it has. A bigger one waits until the window stops moving.
        else if (needed > pixels) grow.restart()
    }
    function load() {
        const url = "image://art/" + current + "?w=" + pixels
        if (ready) return (front === first ? second : first).source = url
        // One that's already in memory shows right away. Only one that has to load fades in.
        fades = false
        front.source = url
        fades = true
    }
    function swap(image) {
        if (image === front || image.status !== Image.Ready) return
        const old = front
        front = image
        old.source = ""
    }
    onSourceChanged: look()
    onNeededChanged: look()
    onVisibleChanged: if (visible) look()
    Component.onCompleted: look()
    Timer { id: grow; interval: 250; onTriggered: if (art.visible && art.current && art.needed > art.pixels) { art.pixels = art.needed; art.load() } }

    Image { id: first; visible: false; asynchronous: true; onStatusChanged: art.swap(first) }
    Image { id: second; visible: false; asynchronous: true; onStatusChanged: art.swap(second) }
    ShaderEffect {
        anchors.fill: parent
        opacity: art.ready ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { enabled: art.fades; NumberAnimation { duration: 300 } }
        property var source: art.front
        property real radius: art.radius
        property real zoom: art.zoom
        property real aim: art.aim
        property real sharpness: Screen.devicePixelRatio
        property size size: Qt.size(width, height)
        property size picture: Qt.size(Math.max(1, art.front.implicitWidth), Math.max(1, art.front.implicitHeight))
        fragmentShader: "qrc:/assets/shaders/art.frag.qsb"
    }
    Behavior on zoom { NumberAnimation { duration: 500; easing.type: Easing.OutCubic } }
}
