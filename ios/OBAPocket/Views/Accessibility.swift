import SwiftUI

extension View {
    /// Has VoiceOver say each announcement as it's made, even the same
    /// words twice, at its priority.
    func announces(_ announcement: Announcement?) -> some View {
        onChange(of: announcement) { _, announcement in announcement?.post() }
    }

    /// Material over the map, or a solid background with Reduce
    /// Transparency.
    func overlayBackground<S: Shape>(in shape: S) -> some View {
        modifier(OverlayBackground(shape: shape, shadowed: false))
    }

    /// A button floating over the map: its background, with one shadow for
    /// the shape (not one behind each piece of text). The shadow is on the
    /// background alone: a compositing group around the material would
    /// keep it from blurring the map behind.
    func floatingControl<S: Shape>(in shape: S) -> some View {
        modifier(OverlayBackground(shape: shape, shadowed: true))
    }
}

extension Announcement {
    /// Has VoiceOver say it now, at its priority.
    func post() {
        guard !text.isEmpty else { return }
        var spoken = AttributedString(text)
        spoken.accessibilitySpeechAnnouncementPriority = switch priority {
        case .low: .low
        case .normal: .default
        case .high: .high
        }
        AccessibilityNotification.Announcement(spoken).post()
    }
}

extension DynamicTypeSize {
    /// Side by side, or stacked when the text is very large.
    func layout(horizontal: HStackLayout, stacked: VStackLayout) -> AnyLayout {
        isAccessibilitySize ? AnyLayout(stacked) : AnyLayout(horizontal)
    }
}

/// A scrolling screen with its buttons pinned below it, or, at the
/// accessibility text sizes (where pinned buttons would cover the screen),
/// after its content.
struct ScrollingScreen<Content: View, Actions: View>: View {
    @ViewBuilder let content: () -> Content
    @ViewBuilder let actions: () -> Actions
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        if typeSize.isAccessibilitySize {
            ScrollView {
                VStack(spacing: 32) {
                    content()
                    actions()
                }
            }
        } else {
            ScrollView { content() }
                .scrollBounceBehavior(.basedOnSize)
                .safeAreaInset(edge: .bottom) { actions() }
        }
    }
}

extension View {
    /// No blur where content scrolls under an edge (iOS 26): it fades text
    /// below readable contrast.
    @ViewBuilder func withoutScrollEdgeBlur() -> some View {
        if #available(iOS 26, *) {
            scrollEdgeEffectHidden(true)
        } else {
            self
        }
    }
}

private struct OverlayBackground<S: Shape>: ViewModifier {
    let shape: S
    let shadowed: Bool
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        content.background {
            Group {
                if reduceTransparency {
                    shape.fill(Color(.secondarySystemBackground))
                } else {
                    shape.fill(.regularMaterial)
                }
            }
            .shadow(color: .black.opacity(shadowed ? 0.2 : 0), radius: 2, y: 1)
        }
    }
}
