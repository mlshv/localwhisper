use accessibility::{AXAttribute, AXUIElement};
use core_foundation::{
    base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString,
};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use std::thread;
use std::time::Duration;
use tracing::{error, info, warn};

// Import the low-level function directly from the -sys crate.
use accessibility_sys::AXUIElementSetAttributeValue;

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
        "axtextfield" | "axtextarea" | "axsearchfield" | "axcombobox" | "axwebarea"
    ) || role_lower.contains("text")
}

fn get_focused_element() -> Result<AXUIElement, String> {
    let system_wide = AXUIElement::system_wide();
    let focused_element_attr = AXAttribute::new(&CFString::new("AXFocusedUIElement"));

    match system_wide.attribute(&focused_element_attr) {
        Ok(focused_element_any) => {
            if let Some(focused_element) = focused_element_any.downcast::<AXUIElement>() {
                Ok(focused_element)
            } else {
                Err("Could not downcast focused element to AXUIElement".to_string())
            }
        }
        Err(e) => Err(format!("Could not get focused UI element: {:?}", e)),
    }
}

fn is_focused_element_text_input() -> bool {
    match get_focused_element() {
        Ok(focused_element) => {
            let role_attr = AXAttribute::new(&CFString::new("AXRole"));
            if let Ok(role_any) = focused_element.attribute(&role_attr) {
                if let Some(role) = role_any.downcast::<CFString>() {
                    let role_string = role.to_string();
                    info!("Focused element role: {}", role_string);
                    return is_text_input_role(&role_string);
                }
            }
            warn!("Could not determine role of focused element.");
            false
        }
        Err(e) => {
            warn!("Failed to get focused element: {}", e);
            false
        }
    }
}

pub fn get_focused_app_pid() -> Option<i32> {
    info!("Checking for focused text input...");
    if !is_focused_element_text_input() {
        warn!("Focused element is not a text input.");
        return None;
    }

    info!("Focused element is a text input, getting PID.");
    if let Some(_mtm) = MainThreadMarker::new() {
        unsafe {
            let workspace = NSWorkspace::sharedWorkspace();
            if let Some(front_app) = workspace.frontmostApplication() {
                let pid = front_app.processIdentifier();
                let current_pid = NSRunningApplication::currentApplication().processIdentifier();
                if pid != current_pid {
                    info!("Found focused app PID: {}", pid);
                    return Some(pid);
                }
            }
        }
    }
    warn!("Could not get focused app PID.");
    None
}

fn insert_text_with_a11y(text: &str) -> Result<(), String> {
    info!(
        "Attempting to insert text using Accessibility API: '{}'",
        text
    );

    let focused_element = get_focused_element()?;
    let cf_text = CFString::new(text);
    let selected_text_attr = CFString::new("AXSelectedText");

    let result = unsafe {
        AXUIElementSetAttributeValue(
            focused_element.as_concrete_TypeRef() as *mut _,
            selected_text_attr.as_concrete_TypeRef() as *const _,
            cf_text.as_concrete_TypeRef() as *const _,
        )
    };

    if result == 0 {
        info!("Successfully inserted text via AXSelectedText");
        Ok(())
    } else {
        let error_message = format!(
            "A11Y text insertion via AXSelectedText failed with code {}",
            result
        );
        error!("{}", error_message);
        Err(error_message)
    }
}

pub fn paste_text_to_app(pid: i32, text: &str) {
    info!("Pasting text to app with PID: {}", pid);
    if let Some(_mtm) = MainThreadMarker::new() {
        unsafe {
            if let Some(target_app) =
                NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            {
                info!("Activating target app...");
                target_app.activateWithOptions(NSApplicationActivationOptions::empty());
                thread::sleep(Duration::from_millis(200));

                info!("Inserting text with A11Y API...");
                if let Err(e) = insert_text_with_a11y(text) {
                    error!("Failed to insert text: {:?}", e);
                }
            } else {
                error!("Could not find running application with PID: {}", pid);
            }
        }
    } else {
        warn!("Failed");
    }
}
