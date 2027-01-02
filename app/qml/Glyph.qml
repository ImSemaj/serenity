import QtQuick
import QtQuick.Shapes

Item {
    id: glyph
    property string name
    property real size: 20
    property color color: "#ffffff"
    readonly property var paths: ({
        play: ["M5 3.5v17L19 12z", 0], pause: ["M6 4h4v16H6zM14 4h4v16h-4z", 0],
        left: ["m15 4-8 8 8 8", 2.4], right: ["m9 4 8 8-8 8", 2.4], up: ["m4 15 8-8 8 8", 2.4], down: ["m4 9 8 8 8-8", 2.4],
        star: ["m12 2.6 2.9 6 6.6.9-4.8 4.6 1.2 6.5-5.9-3.2-5.9 3.2 1.2-6.5L2.5 9.5l6.6-.9z", 0],
        alert: ["M12 3 2 20.5h20zM12 10v4.5M12 17.3v.2", 2.2], close: ["M5 5l14 14M19 5 5 19", 2.2], minimize: ["M5 12h14", 2.2], maximize: ["M5.5 5.5h13v13h-13z", 2],
        gear: ["M8.9 12a3.1 3.1 0 1 0 6.2 0a3.1 3.1 0 1 0 -6.2 0M10.2 2.8h3.6l.6 2.7 1.7 1 2.6-.9 1.8 3.1-2 1.9v2l2 1.9-1.8 3.1-2.6-.9-1.7 1-.6 2.7h-3.6l-.6-2.7-1.7-1-2.6.9-1.8-3.1 2-1.9v-2l-2-1.9 1.8-3.1 2.6.9 1.7-1z", 1.9],
        next: ["M4 4.5v15L15 12zM17 4.5h3v15h-3z", 0], pin: ["M8 3h8l-1.4 6 3.4 3.6H6L9.400 9zM12 13v8", 2],
        volume: ["M4 9.500v5h3.500L12 19V5L7.500 9.500zM15.500 9a4.200 4.200 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11", 2], muted: ["M4 9.500v5h3.500L12 19V5L7.500 9.500zM16 9.500l5 5M21 9.500l-5 5", 2],
        audio: ["M9 18V5.500l11-2V16M9 18a2.700 2.700 0 1 1-5.400 0a2.700 2.700 0 1 1 5.400 0M20 16a2.700 2.700 0 1 1-5.400 0a2.700 2.700 0 1 1 5.400 0", 2],
        subtitles: ["M3 5h18v14H3zM6.500 11.500h5M14 11.500h3.500M6.500 15h3M12 15h5.500", 2], list: ["M4 6h16M4 12h16M4 18h10", 2.2],
        info: ["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M12 11v5.500M12 7.500v.2", 2], full: ["M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5", 2.2], window: ["M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5", 2.2],
        back10: ["M4.500 12a7.500 7.500 0 1 0 2.600-5.700M7.500 2.500v4.200h4.200", 2], on10: ["M19.500 12a7.500 7.500 0 1 1-2.600-5.700M16.500 2.500v4.200h-4.200", 2]
    })
    readonly property var shape: paths[name] || ["", 0]
    implicitWidth: size
    implicitHeight: size

    Shape {
        width: 24
        height: 24
        scale: glyph.size / 24
        transformOrigin: Item.TopLeft
        layer.enabled: true
        layer.samples: 4
        layer.smooth: true
        layer.textureSize: Qt.size(Math.ceil(glyph.size * Screen.devicePixelRatio), Math.ceil(glyph.size * Screen.devicePixelRatio))
        ShapePath {
            strokeWidth: glyph.shape[1] || -1
            strokeColor: glyph.shape[1] ? glyph.color : "transparent"
            fillColor: glyph.shape[1] ? "transparent" : glyph.color
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: glyph.shape[0] }
        }
    }
}
