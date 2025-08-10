use accessibility::{AXAttribute, AXUIElement, AXUIElementAttributes};
use core_foundation::{base::TCFType, string::CFString};
use std::sync::Arc;
use tracing::{debug, info};

// Import the C function for setting attributes
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementSetAttributeValue(
        element: *mut ::std::os::raw::c_void,
        attribute: *const ::std::os::raw::c_void,
        value: *const ::std::os::raw::c_void,
    ) -> i32;
}

/// Thread-safe wrapper for AXUIElement - matches terminator's architecture
#[derive(Clone)]
pub struct ThreadSafeAXUIElement(pub Arc<AXUIElement>);

// Implement Send and Sync manually - terminator's approach
unsafe impl Send for ThreadSafeAXUIElement {}
unsafe impl Sync for ThreadSafeAXUIElement {}

impl ThreadSafeAXUIElement {
    pub fn new(element: AXUIElement) -> Self {
        Self(Arc::new(element))
    }

    pub fn application(pid: i32) -> Self {
        Self(Arc::new(AXUIElement::application(pid)))
    }

    /// Type text to this element - matches terminator's type_text implementation
    pub fn paste_text(&self, text: &str) -> Result<(), String> {
        unsafe { type_text_to_element(&self.0, text) }
    }

    /// Focus this element - matches terminator's focus implementation
    pub fn focus(&self) -> Result<(), String> {
        focus_element(self)
    }

    /// Get the containing application element
    pub fn get_application(&self) -> Option<ThreadSafeAXUIElement> {
        // Start with current element and traverse up to find application
        let mut current = self.0.as_ref().clone();

        loop {
            // Check if current element is an application
            if let Ok(role) = current.role() {
                if role.to_string() == "AXApplication" {
                    return Some(ThreadSafeAXUIElement::new(current));
                }
            }

            // Try to get parent element
            let parent_attr = AXAttribute::new(&CFString::new("AXParent"));
            if let Ok(parent_any) = current.attribute(&parent_attr) {
                if let Some(parent_element) = parent_any.downcast::<AXUIElement>() {
                    current = parent_element;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        None
    }
}

/// Type text to element - based on terminator's type_text implementation
unsafe fn type_text_to_element(element: &AXUIElement, text: &str) -> Result<(), String> {
    info!("Typing text to element: '{}'", text);

    // Create ThreadSafeAXUIElement wrapper to use focus_element
    let wrapped_element = ThreadSafeAXUIElement::new(element.clone());

    // First, try to focus the element, but continue even if focus fails for web inputs
    match focus_element(&wrapped_element) {
        Ok(_) => info!("Successfully focused element for typing"),
        Err(e) => {
            info!("Focus failed, but continuing with type_text: {:?}", e);
            // Click the element, which is often needed for web inputs
            if let Err(click_err) = click_element(element) {
                info!("Click also failed: {:?}", click_err);
            }
        }
    }

    // Check if this is a web input by examining the role
    let is_web_input = {
        let role_attr = AXAttribute::new(&CFString::new("AXRole"));
        if let Ok(role_any) = element.attribute(&role_attr) {
            if let Some(role) = role_any.downcast::<CFString>() {
                let role_string = role.to_string().to_lowercase();
                info!("Role attribute: {:?}", role_string);
                role_string.contains("web") || role_string.contains("generic")
            } else {
                false
            }
        } else {
            false
        }
    };

    // For web inputs, we might need a different approach
    if is_web_input {
        info!("Detected web input, using specialized handling");
        // Try different attribute names that web inputs might use
        for attr_name in &["AXSelectedText", "AXValue", "AXValueAttribute", "AXText"] {
            let cf_string = CFString::new(text);
            unsafe {
                let element_ref = element.as_concrete_TypeRef() as *mut ::std::os::raw::c_void;
                let attr_str = CFString::new(attr_name);
                let attr_str_ref = attr_str.as_concrete_TypeRef() as *const ::std::os::raw::c_void;
                let value_ref = cf_string.as_concrete_TypeRef() as *const ::std::os::raw::c_void;

                let result = AXUIElementSetAttributeValue(element_ref, attr_str_ref, value_ref);
                if result == 0 {
                    debug!("Successfully set text using {}", attr_name);
                    return Ok(());
                }
            }
        }
    }

    // Standard approach for native controls
    let cf_string = CFString::new(text);
    let result = AXUIElementSetAttributeValue(
        element.as_concrete_TypeRef() as *mut _,
        CFString::new("AXValue").as_concrete_TypeRef() as *const _,
        cf_string.as_concrete_TypeRef() as *const _,
    );

    if result != 0 {
        info!(
            "Failed to set text value via AXValue: error code {}",
            result
        );
        return Err(format!("Failed to set text: error code {}", result));
    }

    Ok(())
}

/// Focus element - based on terminator's focus implementation
fn focus_element(element: &ThreadSafeAXUIElement) -> Result<(), String> {
    // First try using the AXRaise action
    let raise_attr = AXAttribute::new(&CFString::new("AXRaise"));
    if let Ok(_) = element.0.perform_action(&raise_attr.as_CFString()) {
        info!("Successfully raised element");

        // Now try to directly focus the element by getting its application
        if let Some(app_element) = element.get_application() {
            // Set this element as focused on the application
            unsafe {
                let result = AXUIElementSetAttributeValue(
                    app_element.0.as_concrete_TypeRef() as *mut _,
                    CFString::new("AXFocusedUIElement").as_concrete_TypeRef() as *const _,
                    element.0.as_concrete_TypeRef() as *const _,
                );
                if result == 0 {
                    info!("Successfully set focus to element");
                    return Ok(());
                } else {
                    info!("Failed to set element as focused: error code {}", result);
                }
            }
        } else {
            info!("Could not find application element for focus");
        }
    }

    // If AXRaise failed or setting focus failed, try clicking as a fallback
    info!("Attempting to focus by clicking the element");
    unsafe { click_element(&element.0) }
        .map_err(|e| format!("Focus failed via both AXRaise and click: {}", e))
}

unsafe fn click_element(element: &AXUIElement) -> Result<(), String> {
    // Get element position for clicking
    let position_attr = AXAttribute::new(&CFString::new("AXPosition"));
    if let Ok(_position) = element.attribute(&position_attr) {
        // This is a simplified click - in a full implementation you'd use CGEvents
        debug!("Would click element at position");
        Ok(())
    } else {
        Err("Could not get element position for clicking".to_string())
    }
}
