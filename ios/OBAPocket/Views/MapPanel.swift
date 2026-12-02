import FloatingPanel
import SwiftUI

/// How far up the panel under the map is pulled.
enum SheetDetent: CaseIterable {
    /// Just the header: the most map.
    case collapsed
    /// Part way up.
    case medium
    /// Nearly the whole screen.
    case large

    var larger: SheetDetent {
        switch self {
        case .collapsed: .medium
        case .medium, .large: .large
        }
    }

    /// FloatingPanel's name for it.
    var panelState: FloatingPanelState {
        switch self {
        case .collapsed: .tip
        case .medium: .half
        case .large: .full
        }
    }

    init?(_ state: FloatingPanelState) {
        switch state {
        case .tip: self = .collapsed
        case .half: self = .medium
        case .full: self = .large
        default: return nil
        }
    }
}

/// Where the panel under the map rests: just its header, part way up, or
/// nearly the whole screen. A class (FloatingPanel's protocol is
/// Objective-C), so make a new one only when `tipHeight` changes:
/// FloatingPanel lays the panel out again for each new one.
final class MapPanelLayout: FloatingPanelLayout {
    /// The header's height: the panel at its smallest.
    let tipHeight: CGFloat

    init(tipHeight: CGFloat) {
        self.tipHeight = tipHeight
    }

    let position: FloatingPanelPosition = .bottom
    let initialState: FloatingPanelState = .half

    var anchors: [FloatingPanelState: FloatingPanelLayoutAnchoring] {
        [
            .full: FloatingPanelLayoutAnchor(absoluteInset: 8, edge: .top, referenceGuide: .safeArea),
            .half: FloatingPanelLayoutAnchor(fractionalInset: 0.4, edge: .bottom, referenceGuide: .safeArea),
            .tip: FloatingPanelLayoutAnchor(absoluteInset: tipHeight, edge: .bottom, referenceGuide: .safeArea),
        ]
    }

    /// The map stays bright and in use under the panel.
    func backdropAlpha(for state: FloatingPanelState) -> CGFloat { 0 }
}

/// The panel under the map's layout: a header that always shows (the
/// panel's smallest size) above content that scrolls. FloatingPanel does
/// the dragging, and hands a drag on the content to the panel until it's
/// all the way up.
struct MapSheet<Header: View, Content: View>: View {
    let proxy: FloatingPanelProxy
    /// The header's height, for the panel's smallest size.
    @Binding var headerHeight: CGFloat
    @ViewBuilder let header: () -> Header
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            header()
                // Whole, never squeezed to fit: the panel's smallest size
                // grows to show it, and the content scrolls under it.
                .fixedSize(horizontal: false, vertical: true)
                // Clear of the grabber.
                .padding(.top, 20)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { headerHeight = $0 }
            ScrollView {
                content()
            }
            .scrollBounceBehavior(.basedOnSize)
            // No blur at the edges: it fades the rows' text.
            .withoutScrollEdgeBlur()
            .floatingPanelScrollTracking(proxy: proxy)
            // To the bottom of the screen, under the home indicator (the
            // scroll view insets its content's end clear of it). Outside
            // the tracking: it hosts the scroll view in a controller of its
            // own, which the panel would otherwise lay out above that edge.
            .ignoresSafeArea(.container, edges: .bottom)
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .background { PanelBackground() }
    }
}

/// Glass on iOS 26 (a solid grey with Reduce Transparency, or before). Twice
/// the panel's height, so the panel pulled past the top shows no gap.
private struct PanelBackground: View {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        GeometryReader { geometry in
            fill
                .frame(height: geometry.size.height * 2)
        }
        .ignoresSafeArea()
    }

    @ViewBuilder private var fill: some View {
        if #available(iOS 26, *), !reduceTransparency {
            // Tinted towards the background: clear glass over a busy map
            // leaves grey text short of readable contrast.
            Color.clear.glassEffect(.regular.tint(Color(.systemBackground).opacity(0.35)), in: .rect)
        } else {
            Color(.secondarySystemBackground)
        }
    }
}
