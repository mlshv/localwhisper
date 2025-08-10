use accessibility::{AXAttribute, AXUIElement, AXUIElementAttributes};
use core_foundation::{
    base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString,
};
use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use tracing::{debug, info, warn};

// Link the ApplicationServices framework, which contains the Accessibility APIs.
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {}

pub fn request_a11y_permission() -> bool {
    info!("inside request_a11y_permission");
    let accessibility_enabled = unsafe {
        use core_foundation::dictionary::CFDictionaryRef;

        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        }

        let check_attr = CFString::new("AXTrustedCheckOptionPrompt");
        // bind the CFDictionary to extend its lifetime until after the call
        let options_dict = CFDictionary::from_CFType_pairs(&[(
            check_attr.as_CFType(),
            CFBoolean::true_value().as_CFType(),
        )]);
        let options = options_dict.as_concrete_TypeRef();
        AXIsProcessTrustedWithOptions(options)
    };

    if !accessibility_enabled {
        warn!("Accessibility permissions not granted. Please enable them in System Settings.");
    }

    accessibility_enabled
}

pub fn is_a11y_allowed() -> bool {
    let accessibility_enabled = unsafe {
        use core_foundation::dictionary::CFDictionaryRef;

        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        }

        AXIsProcessTrustedWithOptions(std::ptr::null())
    };

    return accessibility_enabled;
}

fn is_text_input_role(role: &str) -> bool {
    let role_lower = role.to_lowercase();
    matches!(
        role_lower.as_str(),
        "axtextfield"
            | "axtextarea"
            | "axsearchfield"
            | "axcombobox"
            | "axwebarea"
            | "axgroup"
            | "axgenericelement"
            | "axtext"
            | "axtextedit"
            | "axurifield"
            | "axaddressfield"
            | "axstatictext"
    ) || role_lower.contains("text")
        || role_lower.contains("web")
        || role_lower.contains("generic")
        || role_lower.contains("edit")
}

pub fn get_focused_element() -> Result<AXUIElement, String> {
    let system_wide = AXUIElement::system_wide();
    let focused_app_attr = AXAttribute::new(&CFString::new("AXFocusedApplication"));
    let focused_element_attr = AXAttribute::new(&CFString::new("AXFocusedUIElement"));

    // Get the focused application first
    let focused_app = system_wide
        .attribute(&focused_app_attr)
        .map_err(|e| format!("Failed to get focused application: {}", e))?;

    if let Some(app_element) = focused_app.downcast::<AXUIElement>() {
        // Then get the focused element within that application
        let focused_element = app_element
            .attribute(&focused_element_attr)
            .map_err(|e| format!("Failed to get focused element within application: {}", e))?;

        if let Some(element) = focused_element.downcast::<AXUIElement>() {
            Ok(element)
        } else {
            Err("Focused element attribute did not contain a valid AXUIElement".to_string())
        }
    } else {
        Err("Focused application attribute did not contain a valid AXUIElement".to_string())
    }
}

pub fn get_focused_element_for_text_input() -> Option<AXUIElement> {
    info!("Checking for focused text input...");

    // First try the standard approach
    match get_focused_element() {
        Ok(focused_element) => {
            let role_attr = AXAttribute::new(&CFString::new("AXRole"));
            if let Ok(role_any) = focused_element.attribute(&role_attr) {
                if let Some(role) = role_any.downcast::<CFString>() {
                    let role_string = role.to_string();
                    info!("Focused element role: {}", role_string);
                    if is_text_input_role(&role_string) {
                        info!("Found focused text input element");
                        return Some(focused_element);
                    }
                }
            }
            warn!("Focused element is not a text input, trying browser fallback...");

            // Try browser-specific fallback
            if let Some(browser_element) = get_browser_text_input_fallback() {
                return Some(browser_element);
            }
        }
        Err(e) => {
            warn!(
                "Failed to get focused element: {}, trying browser fallback...",
                e
            );

            // Try browser-specific fallback when standard approach fails
            if let Some(browser_element) = get_browser_text_input_fallback() {
                return Some(browser_element);
            }
        }
    }

    None
}

fn get_browser_text_input_fallback() -> Option<AXUIElement> {
    info!("Attempting browser text input fallback...");

    // Get the frontmost application
    if let Some(_mtm) = MainThreadMarker::new() {
        unsafe {
            let workspace = NSWorkspace::sharedWorkspace();
            if let Some(front_app) = workspace.frontmostApplication() {
                let app_name = front_app
                    .localizedName()
                    .map(|name| name.to_string())
                    .unwrap_or_default()
                    .to_lowercase();
                info!("Frontmost app: {}", app_name);

                // Check if it's a known browser
                let is_browser = app_name.contains("chrome")
                    || app_name.contains("safari")
                    || app_name.contains("firefox")
                    || app_name.contains("arc")
                    || app_name.contains("edge")
                    || app_name.contains("brave")
                    || app_name.contains("opera")
                    || app_name.contains("vivaldi")
                    || app_name.contains("electron");

                let ax_element = AXUIElement::application(front_app.processIdentifier());

                if is_browser {
                    info!("Detected browser application, using web content search");
                    return find_web_text_input(ax_element);
                }
            }
        }
    }

    None
}

fn find_web_text_input(app_element: AXUIElement) -> Option<AXUIElement> {
    info!("Searching for web text input elements...");

    // CRITICAL: Read the role first to trigger accessibility tree initialization
    // This fixes the -25212 (kAXErrorNoValue) error that occurs when the
    // accessibility tree isn't properly initialized
    match app_element.role() {
        Ok(role) => {
            info!(
                "Application element role: {} (accessibility tree initialized)",
                role.to_string()
            );
            if role.to_string() != "AXApplication" {
                warn!("Expected AXApplication role, got: {}", role.to_string());
            }
        }
        Err(e) => {
            warn!(
                "Failed to get application role (accessibility tree may not be initialized): {:?}",
                e
            );
            // Continue anyway, as some apps might still work
        }
    }

    info!("Using terminator-style tree walker for browser search...");
    return find_text_input_with_walker(&app_element);
}

// Terminator-style tree walker implementation
fn find_text_input_with_walker(root: &AXUIElement) -> Option<AXUIElement> {
    let walker = TreeWalkerWithWindows::new();
    let finder = TextInputFinder::new();

    walker.walk(root, &finder);

    finder.get_result()
}

// Tree walker based on terminator's implementation
struct TreeWalkerWithWindows {
    visited: std::cell::RefCell<std::collections::HashSet<AXUIElementWrapper>>,
}

impl TreeWalkerWithWindows {
    fn new() -> Self {
        Self {
            visited: std::cell::RefCell::new(std::collections::HashSet::new()),
        }
    }

    fn walk(&self, root: &AXUIElement, visitor: &dyn TreeVisitor) {
        let _ = self.walk_one(root, visitor);
    }

    fn walk_one(&self, element: &AXUIElement, visitor: &dyn TreeVisitor) -> TreeWalkerFlow {
        let element_wrapper = AXUIElementWrapper {
            element: element.clone(),
        };

        // Check if already visited (cycle detection)
        if self.visited.borrow().contains(&element_wrapper) {
            return TreeWalkerFlow::SkipSubtree;
        }

        // Mark as visited
        self.visited.borrow_mut().insert(element_wrapper);

        let mut flow = visitor.enter_element(element);

        if flow == TreeWalkerFlow::Continue {
            // First try to get windows (if this is an application element)
            if let Ok(windows) = element.windows() {
                info!("Found {} windows to traverse", windows.len());
                for window in windows.iter() {
                    let window_flow = self.walk_one(&window, visitor);
                    if window_flow == TreeWalkerFlow::Exit {
                        flow = window_flow;
                        break;
                    }
                }
            }

            // Try window (main approach) if we haven't exited yet
            if flow != TreeWalkerFlow::Exit {
                if let Ok(window) = element.window() {
                    let window_flow = self.walk_one(&window, visitor);
                    if window_flow == TreeWalkerFlow::Exit {
                        flow = window_flow;
                    }
                }
            }

            // Continue with regular children if we haven't exited
            if flow == TreeWalkerFlow::Continue {
                if let Ok(children) = element.children() {
                    info!("Found {} children to traverse", children.len());
                    for child in children.iter() {
                        let child_flow = self.walk_one(&child, visitor);
                        if child_flow == TreeWalkerFlow::Exit {
                            flow = child_flow;
                            break;
                        }
                    }
                }
            }
        }

        visitor.exit_element(element);
        flow
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum TreeWalkerFlow {
    Continue,
    SkipSubtree,
    Exit,
}

trait TreeVisitor {
    fn enter_element(&self, element: &AXUIElement) -> TreeWalkerFlow;
    fn exit_element(&self, element: &AXUIElement);
}

// Text input finder implementation
struct TextInputFinder {
    result: std::cell::RefCell<Option<AXUIElement>>,
    depth: std::cell::Cell<usize>,
}

impl TextInputFinder {
    fn new() -> Self {
        Self {
            result: std::cell::RefCell::new(None),
            depth: std::cell::Cell::new(0),
        }
    }

    fn get_result(&self) -> Option<AXUIElement> {
        self.result.borrow().clone()
    }
}

impl TreeVisitor for TextInputFinder {
    fn enter_element(&self, element: &AXUIElement) -> TreeWalkerFlow {
        self.depth.set(self.depth.get() + 1);

        // Stop at max depth to prevent infinite loops
        if self.depth.get() > 100 {
            return TreeWalkerFlow::SkipSubtree;
        }

        let role_attr = AXAttribute::new(&CFString::new("AXRole"));
        if let Ok(role_any) = element.attribute(&role_attr) {
            if let Some(role) = role_any.downcast::<CFString>() {
                let role_string = role.to_string();
                debug!(
                    "Checking element at depth {}: {}",
                    self.depth.get(),
                    role_string
                );

                if is_text_input_role(&role_string) {
                    info!("Found potential text input role: {}", role_string);

                    // Check if focused
                    let focused_attr = AXAttribute::new(&CFString::new("AXFocused"));
                    if let Ok(focused_any) = element.attribute(&focused_attr) {
                        if let Some(focused) = focused_any.downcast::<CFBoolean>() {
                            if focused == CFBoolean::true_value() {
                                info!("Found focused text input: {}", role_string);
                                *self.result.borrow_mut() = Some(element.clone());
                                return TreeWalkerFlow::Exit;
                            }
                        }
                    }

                    // Check if it has a value (active text field)
                    let value_attr = AXAttribute::new(&CFString::new("AXValue"));
                    if let Ok(value_any) = element.attribute(&value_attr) {
                        if let Some(_value) = value_any.downcast::<CFString>() {
                            info!("Found text input with value: {}", role_string);
                            *self.result.borrow_mut() = Some(element.clone());
                            return TreeWalkerFlow::Exit;
                        }
                    }

                    // For web inputs, sometimes we need to be less strict
                    if role_string.contains("Web") || role_string.contains("Generic") {
                        info!(
                            "Found web element, accepting as potential input: {}",
                            role_string
                        );
                        *self.result.borrow_mut() = Some(element.clone());
                        return TreeWalkerFlow::Exit;
                    }
                }
            }
        }

        TreeWalkerFlow::Continue
    }

    fn exit_element(&self, _element: &AXUIElement) {
        self.depth.set(self.depth.get() - 1);
    }
}

// Element wrapper for cycle detection
#[derive(Clone)]
struct AXUIElementWrapper {
    element: AXUIElement,
}

impl PartialEq for AXUIElementWrapper {
    fn eq(&self, other: &Self) -> bool {
        unsafe {
            let self_ref = self.element.as_concrete_TypeRef();
            let other_ref = other.element.as_concrete_TypeRef();
            core_foundation::base::CFEqual(self_ref as _, other_ref as _) != 0
        }
    }
}

impl Eq for AXUIElementWrapper {}

impl std::hash::Hash for AXUIElementWrapper {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        unsafe {
            let element_ref = self.element.as_concrete_TypeRef();
            let hash_value = core_foundation::base::CFHash(element_ref as _);
            state.write_u64(hash_value as u64);
        }
    }
}
