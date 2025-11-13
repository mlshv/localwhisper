#[cfg(test)]
mod packaging_tests {
    use std::path::Path;

    #[test]
    fn info_plist_contains_screen_recording_usage_description() {
        let info_plist_path = Path::new("Info.plist");
        assert!(info_plist_path.exists(), "Info.plist file must exist");
        
        let content = std::fs::read_to_string(info_plist_path)
            .expect("Should be able to read Info.plist");
        
        assert!(
            content.contains("<key>NSScreenRecordingUsageDescription</key>"),
            "Info.plist must contain NSScreenRecordingUsageDescription key for ScreenCaptureKit"
        );
        
        // Check that the usage description is not empty
        let lines: Vec<&str> = content.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("<key>NSScreenRecordingUsageDescription</key>") {
                if let Some(next_line) = lines.get(i + 1) {
                    assert!(
                        next_line.contains("<string>") && next_line.contains("</string>"),
                        "NSScreenRecordingUsageDescription must have a non-empty value"
                    );
                    break;
                }
            }
        }
    }

    #[test]
    fn entitlements_plist_contains_screencapture_entitlement() {
        let entitlements_path = Path::new("entitlements.plist");
        assert!(entitlements_path.exists(), "entitlements.plist file must exist");
        
        let content = std::fs::read_to_string(entitlements_path)
            .expect("Should be able to read entitlements.plist");
        
        assert!(
            content.contains("<key>com.apple.security.screencapture</key>"),
            "entitlements.plist must contain com.apple.security.screencapture key for ScreenCaptureKit"
        );
        
        // Check that the entitlement is enabled
        let lines: Vec<&str> = content.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("<key>com.apple.security.screencapture</key>") {
                if let Some(next_line) = lines.get(i + 1) {
                    assert!(
                        next_line.contains("<true/>"),
                        "com.apple.security.screencapture must be set to true"
                    );
                    break;
                }
            }
        }
    }

    #[test]
    fn capabilities_json_includes_required_permissions() {
        let capabilities_path = Path::new("capabilities/default.json");
        assert!(capabilities_path.exists(), "capabilities/default.json must exist");
        
        let content = std::fs::read_to_string(capabilities_path)
            .expect("Should be able to read capabilities/default.json");
        
        let json: serde_json::Value = serde_json::from_str(&content)
            .expect("capabilities/default.json must be valid JSON");
        
        let permissions = json["permissions"].as_array()
            .expect("capabilities must have permissions array");
        
        // Check for dialog plugin permission needed for first-run UX
        assert!(
            permissions.iter().any(|p| p.as_str().unwrap_or("").starts_with("dialog:")),
            "capabilities must include dialog plugin permissions for first-run permission UX"
        );
    }

    #[test]
    fn first_run_permission_check_exists() {
        // This test checks that we have code to handle first-run permission requests
        // For now it will fail because we haven't implemented this yet
        
        // Check for a permission check module or function
        let lib_path = Path::new("src/lib.rs");
        let lib_content = std::fs::read_to_string(lib_path)
            .expect("Should be able to read src/lib.rs");
        
        assert!(
            lib_content.contains("check_permissions") || lib_content.contains("request_permissions"),
            "lib.rs must contain permission checking/requesting functionality"
        );
    }

    #[test]
    fn permission_error_handling_exists() {
        // Check that we have proper error handling for permission denials
        let lib_path = Path::new("src/lib.rs");
        let lib_content = std::fs::read_to_string(lib_path)
            .expect("Should be able to read src/lib.rs");
        
        assert!(
            lib_content.contains("PermissionDenied") || lib_content.contains("permission_denied"),
            "lib.rs must contain permission denial error handling"
        );
    }
}