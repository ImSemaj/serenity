import QtQuick

/* The report for what's playing now, kept up to date. */
Report {
    id: numbers
    Timer { interval: 1000; running: numbers.visible; repeat: true; triggeredOnStart: true; onTriggered: app.ask("diagnostics", {}, answer => { if (answer.ok && answer.value.now) numbers.about = answer.value.now }) }
}
