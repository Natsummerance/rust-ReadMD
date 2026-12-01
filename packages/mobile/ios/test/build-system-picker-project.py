#!/usr/bin/env python3
"""Create an isolated XCTest project; never edit the product Xcode project."""
import json
from pathlib import Path
import plistlib
import sys

source = Path(__file__).resolve().parent
repo = source.parents[3]
output = Path(sys.argv[1]).resolve()
output.mkdir(parents=True, exist_ok=True)
project = output / 'SystemPickerQA.xcodeproj'
project.mkdir(exist_ok=True)
objects = {}

def add(kind, **values):
    key = f'{len(objects) + 1:024X}'
    objects[key] = dict(isa=kind, **values)
    return key

def ref(path, kind='sourcecode.swift'):
    return add('PBXFileReference', lastKnownFileType=kind, path=str(path), sourceTree='<absolute>')

def build_ref(path, kind='sourcecode.swift'):
    return add('PBXBuildFile', fileRef=ref(path, kind))

host_sources = [source / 'SystemPickerHarness.swift', source / 'SystemPickerFixtures.swift', source.parent / 'Reader.swift', source.parent / 'Documents.swift', source.parent / 'MobileSave.swift']
host_phase = add('PBXSourcesBuildPhase', buildActionMask=2147483647, files=[build_ref(p) for p in host_sources], runOnlyForDeploymentPostprocessing=0)
resource_phase = add('PBXResourcesBuildPhase', buildActionMask=2147483647, files=[build_ref(repo / 'assets', 'folder')], runOnlyForDeploymentPostprocessing=0)
test_phase = add('PBXSourcesBuildPhase', buildActionMask=2147483647, files=[build_ref(source / 'SystemPickerUITests.swift'), build_ref(source / 'SystemPickerFixtures.swift')], runOnlyForDeploymentPostprocessing=0)
host_product = add('PBXFileReference', explicitFileType='wrapper.application', path='ReadMDPickerQA.app', sourceTree='BUILT_PRODUCTS_DIR')
test_product = add('PBXFileReference', explicitFileType='wrapper.cfbundle', path='SystemPickerUITests.xctest', sourceTree='BUILT_PRODUCTS_DIR')
products = add('PBXGroup', children=[host_product, test_product], name='Products', sourceTree='<group>')
main_group = add('PBXGroup', children=[products], sourceTree='<group>')

common = dict(SDKROOT='iphoneos', IPHONEOS_DEPLOYMENT_TARGET='17.0', SWIFT_VERSION='5.0', CODE_SIGNING_ALLOWED='NO', TARGETED_DEVICE_FAMILY='1', SUPPORTED_PLATFORMS='iphonesimulator', ARCHS='arm64', ONLY_ACTIVE_ARCH='YES', SWIFT_OPTIMIZATION_LEVEL='-Onone')

def config_list(values):
    refs = [add('XCBuildConfiguration', name=name, buildSettings={**common, **values}) for name in ['Debug', 'Release']]
    return add('XCConfigurationList', buildConfigurations=refs, defaultConfigurationIsVisible=0, defaultConfigurationName='Debug')

host_config = config_list(dict(PRODUCT_NAME='ReadMDPickerQA', PRODUCT_BUNDLE_IDENTIFIER='org.readmd.mobile.pickerqa', INFOPLIST_FILE=str(output / 'HostInfo.plist'), SWIFT_INCLUDE_PATHS=str(repo / 'packages/mobile/include'), OTHER_LDFLAGS='"$(READMD_RUST_LIBRARY)" -framework Security -framework SystemConfiguration -lc++ -lz'))
host = add('PBXNativeTarget', name='ReadMDPickerQA', productName='ReadMDPickerQA', productReference=host_product, productType='com.apple.product-type.application', buildConfigurationList=host_config, buildPhases=[host_phase, resource_phase], buildRules=[], dependencies=[])
test_config = config_list(dict(PRODUCT_NAME='SystemPickerUITests', PRODUCT_BUNDLE_IDENTIFIER='org.readmd.mobile.pickerqa.uitests', GENERATE_INFOPLIST_FILE='YES', TEST_TARGET_NAME='ReadMDPickerQA', LD_RUNPATH_SEARCH_PATHS='$(inherited) @executable_path/Frameworks @loader_path/Frameworks'))
dependency = add('PBXTargetDependency', target=host)
tests = add('PBXNativeTarget', name='SystemPickerUITests', productName='SystemPickerUITests', productReference=test_product, productType='com.apple.product-type.bundle.ui-testing', buildConfigurationList=test_config, buildPhases=[test_phase], buildRules=[], dependencies=[dependency])
project_config = config_list({})
root = add('PBXProject', buildConfigurationList=project_config, compatibilityVersion='Xcode 14.0', developmentRegion='en', knownRegions=['en', 'Base'], mainGroup=main_group, productRefGroup=products, projectDirPath='', projectRoot='', targets=[host, tests], attributes={'TargetAttributes': {tests: {'TestTargetID': host}}})

def pbx(value):
    if isinstance(value, dict):
        return '{\n' + '\n'.join(f'{json.dumps(k)} = {pbx(v)};' for k, v in value.items()) + '\n}'
    if isinstance(value, list):
        return '(' + ','.join(pbx(v) for v in value) + ')'
    return str(value) if isinstance(value, int) else json.dumps(value)

(project / 'project.pbxproj').write_text('// !$*UTF8*$!\n' + pbx(dict(archiveVersion=1, objectVersion=56, objects=objects, rootObject=root)))
with (source.parent / 'Info.plist').open('rb') as handle:
    host_info = plistlib.load(handle)
host_info.update(dict(CFBundleIdentifier='$(PRODUCT_BUNDLE_IDENTIFIER)', CFBundleExecutable='$(EXECUTABLE_NAME)', CFBundleName='ReadMDPickerQA', CFBundleDisplayName='ReadMD Picker QA', CFBundlePackageType='APPL', CFBundleVersion='1', CFBundleShortVersionString='0.0.0', UILaunchScreen={}, UIFileSharingEnabled=True, LSSupportsOpeningDocumentsInPlace=True,
    UIApplicationSceneManifest={'UIApplicationSupportsMultipleScenes': False, 'UISceneConfigurations': {'UIWindowSceneSessionRoleApplication': [{'UISceneConfigurationName': 'Picker QA', 'UISceneDelegateClassName': '$(PRODUCT_MODULE_NAME).SystemPickerHarnessScene'}]}}))
with (output / 'HostInfo.plist').open('wb') as handle:
    plistlib.dump(host_info, handle)

scheme = project / 'xcshareddata/xcschemes'
scheme.mkdir(parents=True, exist_ok=True)
def buildable(target, name, product):
    return f'<BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target}" BuildableName="{product}" BlueprintName="{name}" ReferencedContainer="container:SystemPickerQA.xcodeproj"/>'
app_ref = buildable(host, 'ReadMDPickerQA', 'ReadMDPickerQA.app')
test_ref = buildable(tests, 'SystemPickerUITests', 'SystemPickerUITests.xctest')
(scheme / 'SystemPickerQA.xcscheme').write_text(f'''<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="2720" version="1.3">
<BuildAction parallelizeBuildables="NO" buildImplicitDependencies="YES"><BuildActionEntries>
<BuildActionEntry buildForTesting="YES" buildForRunning="YES" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="YES">{app_ref}</BuildActionEntry>
<BuildActionEntry buildForTesting="YES" buildForRunning="NO" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="YES">{test_ref}</BuildActionEntry>
</BuildActionEntries></BuildAction>
<TestAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.IDEFoundation.Launcher.LLDB" shouldUseLaunchSchemeArgsEnv="YES"><Testables><TestableReference skipped="NO">{test_ref}</TestableReference></Testables></TestAction>
<LaunchAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.IDEFoundation.Launcher.LLDB" launchStyle="0" useCustomWorkingDirectory="NO" ignoresPersistentStateOnLaunch="NO" debugDocumentVersioning="YES" debugServiceExtension="internal" allowLocationSimulation="YES"><BuildableProductRunnable runnableDebuggingMode="0">{app_ref}</BuildableProductRunnable></LaunchAction>
</Scheme>''')
print(project)
