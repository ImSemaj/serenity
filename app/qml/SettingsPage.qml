import QtQuick
import "words.js" as Words

Page {
    id: page
    property string tab: "Home"
    property var about: ({})
    property var anilist: ({ waiting: 0 })
    property bool approving: false
    property string codeProblem
    property var hidden: []
    property var sessions: ({})
    readonly property var home: app.homePage()
    readonly property var libraries: app.settings.libraries
    readonly property var rowNames: ({ watching: "Continue watching", recent: "Recently added", pick: "Can’t decide?" })
    readonly property var languages: [["eng", "English"], ["fre", "French"], ["jpn", "Japanese"], ["kor", "Korean"]]
    topPadding: Theme.fluid(100, 0.06 * Theme.width, 180)
    bottomPadding: 100

    function refresh() {
        app.ask("diagnostics", {}, answer => { if (answer.ok) page.sessions = answer.value })
        app.ask("anilist", {}, answer => { if (answer.ok) page.anilist = answer.value })
        app.ask("hidden", {}, answer => { if (answer.ok) page.hidden = answer.value })
    }
    function changeLibrary(id, change) { app.changeSettings({ libraries: libraries.map(each => each.id === id ? Object.assign({}, each, change) : each) }) }
    function moved(list, from, by) { const next = list.slice(); next.splice(from + by, 0, next.splice(from, 1)[0]); return next }
    Component.onCompleted: { refresh(); app.ask("about", {}, answer => { if (answer.ok) page.about = answer.value }) }
    Connections { target: app; function onRefresh() { page.refresh() } }

    T { x: Theme.edge; text: "Settings"; font.pixelSize: Theme.fluid(32, 0.02 * Theme.width, 56); font.weight: Font.DemiBold; bottomPadding: 28 }
    Row {
        id: body
        // What the tabs leave, and whether a preview fits next to the settings.
        readonly property real rest: width - tabs.width - spacing
        readonly property bool previewing: (page.tab === "Home" || page.tab === "Appearance") && rest - spacing >= 1020 && page.home !== null
        x: Theme.edge
        width: page.width - 2 * Theme.edge
        spacing: Theme.fluid(28, 0.03 * Theme.width, 100)
        Column {
            id: tabs
            width: Theme.fluid(170, 0.11 * Theme.width, 340)
            spacing: 6
            Repeater {
                model: ["Home", "Appearance", "Playback", "Accounts", "App"]
                Rectangle {
                    required property var modelData
                    width: tabs.width; height: 52; radius: 26
                    color: modelData === page.tab ? Qt.rgba(1, 1, 1, 0.2) : tabArea.containsMouse ? Qt.rgba(1, 1, 1, 0.12) : "transparent"
                    activeFocusOnTab: true
                    border.width: activeFocus ? 3 : 0
                    border.color: "#ffffff"
                    Keys.onReturnPressed: page.tab = modelData
                    T { x: 22; anchors.verticalCenter: parent.verticalCenter; text: modelData; font.pixelSize: 1.05 * Theme.base; font.weight: Font.DemiBold }
                    MouseArea { id: tabArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: page.tab = modelData }
                }
            }
        }
        Loader { id: options; width: Math.min(980, body.previewing ? 0.56 * (body.rest - body.spacing) : body.rest); sourceComponent: ({ Home: home, Appearance: appearance, Playback: playback, Accounts: accounts, App: program })[page.tab] }
        Item {
            visible: body.previewing
            width: Math.min(1100, body.rest - body.spacing - options.width)
            height: options.height
            HomePreview {
                width: parent.width
                home: body.previewing ? page.home : null
                most: page.height - Math.max(84, body.y - page.contentY) - 24
                // Stays in view while the settings scroll by.
                y: Math.max(0, Math.min(page.contentY - body.y + 84, parent.height - height))
            }
        }
    }

    Component {
        id: home
        Column {
            Group {
                title: "Top rows"
                Repeater {
                    model: app.settings.topRows
                    Option {
                        required property var modelData
                        required property int index
                        label: page.rowNames[modelData.id]
                        Btn { kind: "bare"; round: true; icon: "up"; tip: "Move up"; enabled: index > 0; onClicked: app.changeSettings({ topRows: page.moved(app.settings.topRows, index, -1) }) }
                        Btn { kind: "bare"; round: true; icon: "down"; tip: "Move down"; enabled: index < app.settings.topRows.length - 1; onClicked: app.changeSettings({ topRows: page.moved(app.settings.topRows, index, 1) }) }
                        Flip { label: "Show"; on: modelData.shown; onFlipped: shown => app.changeSettings({ topRows: app.settings.topRows.map(each => each.id === modelData.id ? { id: each.id, shown } : each) }) }
                    }
                }
                Option {
                    visible: page.hidden.length > 0
                    stacked: true
                    label: "Hidden from Continue watching"
                    help: "Click one to bring it back now. Playing it does the same."
                    Repeater { model: page.hidden; Btn { required property var modelData; weight: Font.Medium; text: modelData.name || "Untitled"; onClicked: app.ask("change-shelf", { id: modelData.id, action: "show" }, answer => answer.ok ? app.refresh() : app.fail(answer)) } }
                }
            }
            Group {
                title: "Media bar"
                Option { label: "Show titles from"; Pills { options: [["recent", "Recently added"], ["unwatched", "Unwatched"], ["random", "Random"]]; value: app.settings.source; onChosen: source => app.changeSettings({ source }) } }
                Option { label: "Change title"; help: "Pauses while your mouse is over it."; Drop { label: "Change title"; value: app.settings.rotateSeconds; options: [6, 9, 15, 0].map(value => ({ value, text: value ? "Every " + value + " seconds" : "Never" })); onChosen: rotateSeconds => app.changeSettings({ rotateSeconds }) } }
            }
            Group {
                title: "Where suggestions come from"
                Option {
                    stacked: true
                    label: "Libraries used by the media bar, Recently added and Can’t decide?"
                    help: "Click one to leave it out. This doesn’t hide its row."
                    Repeater { model: page.libraries; Btn { required property var modelData; weight: Font.Medium; kind: modelData.used ? "solid" : "soft"; text: modelData.name; enabled: !modelData.used || page.libraries.filter(each => each.used).length > 1; onClicked: page.changeLibrary(modelData.id, { used: !modelData.used }) } }
                }
            }
            Group {
                title: "Library rows"
                Option {
                    label: "All libraries"
                    help: "Hidden ones are still under Libraries and in search."
                    Btn { weight: Font.Medium; text: "Show all"; onClicked: app.changeSettings({ libraries: page.libraries.map(each => Object.assign({}, each, { shown: true })) }) }
                    Btn { weight: Font.Medium; text: "Hide all"; onClicked: app.changeSettings({ libraries: page.libraries.map(each => Object.assign({}, each, { shown: false })) }) }
                }
                Repeater {
                    model: page.libraries
                    Option {
                        required property var modelData
                        required property int index
                        label: modelData.name
                        Btn { kind: "bare"; round: true; icon: "up"; tip: "Move up"; enabled: index > 0; onClicked: app.changeSettings({ libraries: page.moved(page.libraries, index, -1) }) }
                        Btn { kind: "bare"; round: true; icon: "down"; tip: "Move down"; enabled: index < page.libraries.length - 1; onClicked: app.changeSettings({ libraries: page.moved(page.libraries, index, 1) }) }
                        Flip { label: "Show " + modelData.name; on: modelData.shown; onFlipped: shown => page.changeLibrary(modelData.id, { shown }) }
                    }
                }
            }
        }
    }
    Component {
        id: appearance
        Column {
            Group { title: "Color"; Option { label: "Background"; help: "Matching takes a deep shade from the picture on screen."; Pills { options: [["artwork", "Match the artwork"], ["dark", "Dark"], ["black", "OLED black"]]; value: app.settings.background; onChosen: background => app.changeSettings({ background }) } } }
            Group { title: "Size"; Option { label: "Posters and cards"; Pills { options: [["small", "Small"], ["medium", "Medium"], ["large", "Large"]]; value: app.settings.size; onChosen: size => app.changeSettings({ size }) } } }
        }
    }
    Component {
        id: playback
        Column {
            Group {
                title: "Audio and subtitles"
                Repeater {
                    model: page.libraries
                    Option {
                        required property var modelData
                        label: modelData.name
                        Drop { label: modelData.name + " audio"; value: modelData.languages.audio; options: [{ value: "", text: "Original audio" }].concat(page.languages.map(each => ({ value: each[0], text: each[1] + " audio" }))); onChosen: audio => page.changeLibrary(modelData.id, { languages: { audio, subtitles: modelData.languages.subtitles } }) }
                        Drop { label: modelData.name + " subtitles"; value: modelData.languages.subtitles; options: [{ value: "off", text: "No subtitles" }].concat(page.languages.map(each => ({ value: each[0], text: each[1] + " subtitles" }))); onChosen: subtitles => page.changeLibrary(modelData.id, { languages: { audio: modelData.languages.audio, subtitles } }) }
                    }
                }
            }
            Group {
                title: "Episodes"
                Option { label: "Play the next episode"; help: "Starts when the current one ends."; Flip { label: "Play the next episode"; on: app.settings.autoplay; onFlipped: autoplay => app.changeSettings({ autoplay }) } }
                Option { label: "Intros and recaps"; help: "Needs the Intro Skipper plugin on your server."; Pills { options: [["skip", "Skip"], ["button", "Show a button"], ["play", "Play"]]; value: app.settings.intros; onChosen: intros => app.changeSettings({ intros }) } }
            }
            Group { title: "Subtitles"; Option { label: "Size"; help: "Large is mpv’s usual size. Starts with the next title you play."; Pills { options: [["small", "Small"], ["medium", "Medium"], ["large", "Large"]]; value: app.settings.subtitleSize; onChosen: subtitleSize => app.changeSettings({ subtitleSize }) } } }
            Group { title: "mpv"; Option { label: "Use my mpv.conf"; help: "Subtitle styling, scaling and shaders come from your own file. Scripts aren’t loaded. Restart Serenity after changing this."; Flip { label: "Use my mpv.conf"; on: app.settings.useMpvConfig; onFlipped: useMpvConfig => app.changeSettings({ useMpvConfig }) } } }
        }
    }
    Component {
        id: accounts
        Column {
            Group {
                title: "Jellyfin"
                Option { label: app.account ? app.account.serverName : ""; help: app.account ? app.account.server : "" }
                Option { label: "Signed in as " + (app.account ? app.account.userName : ""); help: "Watch progress saves to this account."; Btn { weight: Font.Medium; text: "Sign out"; onClicked: app.signOut() } }
            }
            Group {
                title: "AniList"
                Option {
                    visible: !page.anilist.name
                    label: page.anilist.expired ? "Connect AniList again" : "Not connected"
                    help: page.anilist.waiting > 0 ? page.anilist.waiting + " waiting for the same account to be connected again." : "Connect to update your list as you watch."
                    Btn { weight: Font.Medium; text: page.approving ? "Open AniList again" : "Connect"; onClicked: { page.approving = true; app.ask("anilist-url", {}, answer => Qt.openUrlExternally(answer.value)) } }
                }
                Option {
                    visible: !page.anilist.name && page.approving
                    stacked: true
                    label: "Paste the code from AniList"
                    help: page.codeProblem || "Approve Serenity in your browser, then copy the whole code it shows you."
                    Field { id: code; width: Theme.fluid(240, 0.17 * Theme.width, 520); echoMode: TextInput.Password; Accessible.name: "Code from AniList" }
                    Btn { kind: "solid"; text: "Save"; onClicked: app.ask("connect-anilist", { code: code.text }, answer => { page.codeProblem = answer.ok ? "" : answer.message; if (answer.ok) { page.approving = false; code.text = ""; page.refresh() } }) }
                }
                Option {
                    visible: !!page.anilist.name
                    label: "Connected as " + page.anilist.name
                    help: Words.join([page.anilist.last ? "Last recorded: " + page.anilist.last + "." : "Your list updates when you finish something.", page.anilist.waiting > 0 && page.anilist.waiting + " waiting to be sent."], " ")
                    Btn { weight: Font.Medium; text: "Disconnect"; onClicked: app.ask("disconnect-anilist", {}, () => page.refresh()) }
                }
                Option {
                    visible: !!page.anilist.name
                    stacked: true
                    label: "Libraries to sync"
                    help: "Click one to turn it on or off."
                    Repeater { model: page.libraries; Btn { required property var modelData; weight: Font.Medium; kind: modelData.anilist ? "solid" : "soft"; text: modelData.name; onClicked: page.changeLibrary(modelData.id, { anilist: !modelData.anilist }) } }
                }
            }
            Group { title: "Discord"; Option { label: "Show what I’m watching"; help: "Your profile shows the title, its poster and how far in you are."; Flip { label: "Show what I’m watching on Discord"; on: app.settings.discord; onFlipped: discord => app.changeSettings({ discord }) } } }
        }
    }
    Component {
        id: program
        Column {
            Group {
                id: updates
                readonly property var now: app.updates || ({})
                readonly property bool busy: now.state === "checking" || now.state === "installing"
                title: "Updates"
                Option {
                    label: "Serenity " + (page.about.version || "")
                    help: !updates.now.supported ? Qt.platform.os === "windows" ? "This one can’t update itself on Windows yet. New versions are on Serenity’s GitHub page." : "This copy can’t update itself. The one install.sh adds to your app menu can." : ({
                        idle: "Not checked yet.",
                        checking: "Checking…",
                        current: "You have the newest version.",
                        available: "Version " + updates.now.version + " is out.",
                        installing: "Installing version " + updates.now.version + "…",
                        installed: "Version " + updates.now.version + " is installed. It opens the next time you start Serenity.",
                        failed: updates.now.problem || ""
                    })[updates.now.state]
                    Btn { visible: updates.now.state === "installed"; kind: "solid"; text: "Restart now"; onClicked: app.restart() }
                    Btn { visible: updates.now.state === "available"; kind: "solid"; text: "Install"; onClicked: app.ask("check-updates", { install: true }) }
                    Btn { visible: !!updates.now.supported && updates.now.state !== "installed" && updates.now.state !== "available"; enabled: !updates.busy; weight: Font.Medium; text: "Check now"; onClicked: app.ask("check-updates", {}) }
                }
                Option {
                    visible: !!updates.now.supported
                    label: "Install updates automatically"
                    help: "They install while Serenity is open, and never interrupt what you’re watching."
                    Flip { label: "Install updates automatically"; on: app.settings.updates; onFlipped: updates => { app.changeSettings({ updates }); if (updates && app.updates.state === "available") app.ask("check-updates", { install: true }) } }
                }
            }
            Group {
                title: "Shortcuts"
                Repeater {
                    model: [["Search", "Ctrl F"], ["Settings", "Ctrl ,"], ["Fullscreen", "F11"], ["Go back", "Esc"], ["Play or pause", "Space"], ["Back or forward 10 seconds", "← →"], ["Volume", "↑ ↓"], ["Mute", "M"], ["Next episode", "N"], ["Skip intro", "Enter"], ["Playback details", "I"]]
                    Option { required property var modelData; label: modelData[0]; Repeater { model: modelData[1].split(" "); Rectangle { required property var modelData; height: 34; width: Math.max(34, key.implicitWidth + 24); radius: 9; color: Qt.rgba(1, 1, 1, 0.13); T { id: key; anchors.centerIn: parent; text: modelData; font.weight: Font.DemiBold } } } }
                }
            }
            Group {
                title: "Playback reports"
                Option {
                    label: "Last problem"
                    help: page.sessions.failed ? page.sessions.failed.problem + " " + Words.timeOfDay(page.sessions.failed.at) + "." : "Nothing has gone wrong since Serenity opened."
                    Btn { visible: !!page.sessions.failed; weight: Font.Medium; text: "View"; onClicked: app.showReport("failed") }
                }
                Option {
                    label: "Last playback"
                    help: page.sessions.last ? (page.sessions.last.problem || page.sessions.last.how + ".") + " " + Words.timeOfDay(page.sessions.last.at) + "." : "Nothing has played since Serenity opened."
                    Btn { visible: !!page.sessions.last; weight: Font.Medium; text: "View"; onClicked: app.showReport("last") }
                }
            }
            Group {
                title: "About"
                Option { label: page.about.mpv || "mpv couldn’t start"; help: page.about.mpv ? "Plays everything in Serenity." : "Check that mpv is installed." }
                Option { label: "Saved artwork"; help: "Pictures are kept on this PC so pages open faster."; Btn { weight: Font.Medium; text: "Clear"; onClicked: app.ask("clear-art", {}, () => app.say({ text: "Saved artwork is cleared." })) } }
            }
        }
    }
}
