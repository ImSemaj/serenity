import QtQuick
import "words.js" as Words

/* The title's logo, or its name in the same spot when it has none. */
Item {
    id: logo
    property var title
    property real most: 0.24 * Theme.width + 120
    property real tall: Theme.fluid(90, 0.084 * Theme.width, 290)
    readonly property string picture: title && title.images.logo || ""
    readonly property bool drawn: image.status === Image.Ready
    implicitWidth: parent ? parent.width : most
    implicitHeight: drawn ? image.paintedHeight + 8 : picture && image.status !== Image.Error ? tall : name.implicitHeight

    Image {
        id: image
        source: logo.picture ? "image://art/" + logo.picture + "?w=1280" : ""
        asynchronous: true
        width: Math.min(logo.width, logo.most)
        height: Math.min(logo.tall, implicitWidth ? width * implicitHeight / implicitWidth : logo.tall)
        fillMode: Image.PreserveAspectFit
        horizontalAlignment: Image.AlignLeft
        smooth: true
        mipmap: true
        opacity: logo.drawn ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 300 } }
    }
    T {
        id: name
        visible: !logo.picture || image.status === Image.Error
        text: logo.title ? Words.nameOf(logo.title) : ""
        width: parent.width
        wrapMode: Text.WordWrap
        maximumLineCount: 3
        readonly property real big: Theme.fluid(34, 0.034 * Theme.width, 116)
        font.pixelSize: big
        font.weight: Font.DemiBold
        font.letterSpacing: -0.02 * big
        lineHeight: 0.95
    }
}
