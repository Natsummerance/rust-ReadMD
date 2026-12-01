#!/usr/bin/env python3
"""Build only the external fixture App and UI runner; never compile ReadMD/Rust."""
import json
import plistlib
from pathlib import Path
import sys

source = Path(__file__).resolve().parent
output = Path(sys.argv[1]).resolve()
output.mkdir(parents=True, exist_ok=True)
project = output / 'OriginalProviderQA.xcodeproj'
project.mkdir(exist_ok=True)
objects = {}

def add(kind, **values):
    key = f'{len(objects) + 1:024X}'
    objects[key] = dict(isa=kind, **values)
    return key

def build_file(path):
    reference = add('PBXFileReference', lastKnownFileType='sourcecode.swift', path=str(path), sourceTree='<absolute>')
    return add('PBXBuildFile', fileRef=reference)

def phase(paths):
    return add('PBXSourcesBuildPhase', buildActionMask=2147483647,
               files=[build_file(path) for path in paths], runOnlyForDeploymentPostprocessing=0)

common = dict(SDKROOT='iphoneos', IPHONEOS_DEPLOYMENT_TARGET='17.0', SWIFT_VERSION='5.0',
              CODE_SIGNING_ALLOWED='NO', TARGETED_DEVICE_FAMILY='1', SUPPORTED_PLATFORMS='iphonesimulator',
              ARCHS='arm64', ONLY_ACTIVE_ARCH='YES', SWIFT_OPTIMIZATION_LEVEL='-Onone')

def configs(extra):
    values = [add('XCBuildConfiguration', name=name, buildSettings={**common, **extra}) for name in ['Debug', 'Release']]
    return add('XCConfigurationList', buildConfigurations=values, defaultConfigurationIsVisible=0, defaultConfigurationName='Debug')

host_product = add('PBXFileReference', explicitFileType='wrapper.application', path='ReadMDOriginalQA.app', sourceTree='BUILT_PRODUCTS_DIR')
test_product = add('PBXFileReference', explicitFileType='wrapper.cfbundle', path='OriginalProviderUITests.xctest', sourceTree='BUILT_PRODUCTS_DIR')
products = add('PBXGroup', children=[host_product, test_product], name='Products', sourceTree='<group>')
group = add('PBXGroup', children=[products], sourceTree='<group>')
host = add('PBXNativeTarget', name='ReadMDOriginalQA', productName='ReadMDOriginalQA', productReference=host_product,
           productType='com.apple.product-type.application', buildConfigurationList=configs(dict(PRODUCT_NAME='ReadMDOriginalQA',
           PRODUCT_BUNDLE_IDENTIFIER='org.readmd.mobile.originalqa', INFOPLIST_FILE=str(output / 'FixtureInfo.plist'))),
           buildPhases=[phase([source / 'OriginalProviderFixtureApp.swift', source / 'OriginalProviderFixtures.swift'])], buildRules=[], dependencies=[])
dependency = add('PBXTargetDependency', target=host)
test = add('PBXNativeTarget', name='OriginalProviderUITests', productName='OriginalProviderUITests', productReference=test_product,
           productType='com.apple.product-type.bundle.ui-testing', buildConfigurationList=configs(dict(PRODUCT_NAME='OriginalProviderUITests',
           PRODUCT_BUNDLE_IDENTIFIER='org.readmd.mobile.originalqa.uitests', GENERATE_INFOPLIST_FILE='YES', TEST_TARGET_NAME='ReadMDOriginalQA',
           LD_RUNPATH_SEARCH_PATHS='$(inherited) @executable_path/Frameworks @loader_path/Frameworks')),
           buildPhases=[phase([source / 'OriginalProviderUITests.swift', source / 'OriginalProviderFixtures.swift'])], buildRules=[], dependencies=[dependency])
root = add('PBXProject', buildConfigurationList=configs({}), compatibilityVersion='Xcode 14.0', developmentRegion='en', knownRegions=['en', 'Base'],
           mainGroup=group, productRefGroup=products, projectDirPath='', projectRoot='', targets=[host, test], attributes={'TargetAttributes': {test: {'TestTargetID': host}}})

def pbx(value):
    if isinstance(value, dict):
        return '{\n' + '\n'.join(f'{json.dumps(key)} = {pbx(item)};' for key, item in value.items()) + '\n}'
    if isinstance(value, list):
        return '(' + ','.join(pbx(item) for item in value) + ')'
    return str(value) if isinstance(value, int) else json.dumps(value)

(project / 'project.pbxproj').write_text('// !$*UTF8*$!\n' + pbx(dict(archiveVersion=1, objectVersion=56, objects=objects, rootObject=root)))
with (source.parent / 'Info.plist').open('rb') as handle:
    product_info = plistlib.load(handle)
# Keep only type declarations. The fixture must not inherit product URL
# schemes, scene delegates, services or any other ReadMD host integration.
info = {key: product_info[key] for key in ['UTImportedTypeDeclarations'] if key in product_info}
info.update(dict(CFBundleIdentifier='$(PRODUCT_BUNDLE_IDENTIFIER)', CFBundleExecutable='$(EXECUTABLE_NAME)', CFBundleName='ReadMDOriginalQA',
                 CFBundleDisplayName='ReadMD Original QA', CFBundlePackageType='APPL', CFBundleVersion='1', CFBundleShortVersionString='0.0.0',
                 UILaunchScreen={}, UIFileSharingEnabled=True, LSSupportsOpeningDocumentsInPlace=True,
                 UIApplicationSceneManifest={'UIApplicationSupportsMultipleScenes': False, 'UISceneConfigurations': {'UIWindowSceneSessionRoleApplication':
                     [{'UISceneConfigurationName': 'Original QA', 'UISceneDelegateClassName': '$(PRODUCT_MODULE_NAME).OriginalProviderFixtureScene'}]}}))
with (output / 'FixtureInfo.plist').open('wb') as handle:
    plistlib.dump(info, handle)

scheme = project / 'xcshareddata/xcschemes'
scheme.mkdir(parents=True, exist_ok=True)
def reference(target, name, product):
    return f'<BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target}" BuildableName="{product}" BlueprintName="{name}" ReferencedContainer="container:OriginalProviderQA.xcodeproj"/>'
host_ref = reference(host, 'ReadMDOriginalQA', 'ReadMDOriginalQA.app')
test_ref = reference(test, 'OriginalProviderUITests', 'OriginalProviderUITests.xctest')
(scheme / 'OriginalProviderQA.xcscheme').write_text(f'''<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="2720" version="1.3">
<BuildAction parallelizeBuildables="NO" buildImplicitDependencies="YES"><BuildActionEntries>
<BuildActionEntry buildForTesting="YES" buildForRunning="YES" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="YES">{host_ref}</BuildActionEntry>
<BuildActionEntry buildForTesting="YES" buildForRunning="NO" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="YES">{test_ref}</BuildActionEntry>
</BuildActionEntries></BuildAction>
<TestAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.IDEFoundation.Launcher.LLDB" shouldUseLaunchSchemeArgsEnv="YES"><Testables><TestableReference skipped="NO">{test_ref}</TestableReference></Testables></TestAction>
<LaunchAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.IDEFoundation.Launcher.LLDB" launchStyle="0" useCustomWorkingDirectory="NO" ignoresPersistentStateOnLaunch="NO" debugDocumentVersioning="YES" debugServiceExtension="internal" allowLocationSimulation="YES"><BuildableProductRunnable runnableDebuggingMode="0">{host_ref}</BuildableProductRunnable></LaunchAction>
</Scheme>''')
print(project)
