import SwiftUI

extension View {
    /// Has VoiceOver say `text` whenever it appears or changes: a problem,
    /// or setup's progress.
    func announces(_ text: String?) -> some View {
        onChange(of: text) { _, text in
            guard let text, !text.isEmpty else { return }
            AccessibilityNotification.Announcement(text).post()
        }
    }

    /// Has VoiceOver say each announcement, even the same words twice.
    func announces(_ announcement: Announcement?) -> some View {
        onChange(of: announcement) { _, announcement in
            guard let announcement else { return }
            AccessibilityNotification.Announcement(announcement.text).post()
        }
    }

    /// Material over the map, or a solid background with Reduce
    /// Transparency.
    func overlayBackground<S: Shape>(in shape: S) -> some View {
        modifier(OverlayBackground(shape: shape))
    }

    /// Animates `body`'s change, unless the rider has Reduce Motion on.
    func animation<V: Equatable>(unlessReducedMotion animation: Animation?, value: V) -> some View {
        modifier(MotionSensitiveAnimation(animation: animation, value: value))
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
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        if reduceTransparency {
            content.background(Color(.secondarySystemBackground), in: shape)
        } else {
            content.background(.regularMaterial, in: shape)
        }
    }
}

private struct MotionSensitiveAnimation<V: Equatable>: ViewModifier {
    let animation: Animation?
    let value: V
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content.animation(reduceMotion ? nil : animation, value: value)
    }
}
