#!/usr/bin/env python3
"""Build only an XCTest runner. ReadMD is an externally supplied frozen app."""
import json
from pathlib import Path
import sys

output=Path(sys.argv[1]).resolve(); output.mkdir(parents=True,exist_ok=True)
project=output/'FullAppQA.xcodeproj'; project.mkdir(exist_ok=True)
objects={}
def add(kind,**values):
    key=f'{len(objects)+1:024X}'; objects[key]={'isa':kind,**values}; return key
source=Path(sys.argv[2]).resolve() if len(sys.argv)>2 else Path(__file__).with_name('FullAppHandoffUITests.swift').resolve()
ref=add('PBXFileReference',lastKnownFileType='sourcecode.swift',path=str(source),sourceTree='<absolute>')
build=add('PBXBuildFile',fileRef=ref)
phase=add('PBXSourcesBuildPhase',buildActionMask=2147483647,files=[build],runOnlyForDeploymentPostprocessing=0)
product=add('PBXFileReference',explicitFileType='wrapper.cfbundle',path='FullAppHandoffUITests.xctest',sourceTree='BUILT_PRODUCTS_DIR')
products=add('PBXGroup',children=[product],name='Products',sourceTree='<group>')
group=add('PBXGroup',children=[ref,products],sourceTree='<group>')
settings={'SDKROOT':'iphoneos','IPHONEOS_DEPLOYMENT_TARGET':'17.0','SWIFT_VERSION':'5.0','CODE_SIGNING_ALLOWED':'NO','TARGETED_DEVICE_FAMILY':'1','SUPPORTED_PLATFORMS':'iphonesimulator','ARCHS':'arm64','ONLY_ACTIVE_ARCH':'YES','PRODUCT_NAME':'FullAppHandoffUITests','PRODUCT_BUNDLE_IDENTIFIER':'org.readmd.mobile.fullappqa.uitests','GENERATE_INFOPLIST_FILE':'YES','LD_RUNPATH_SEARCH_PATHS':'$(inherited) @executable_path/Frameworks @loader_path/Frameworks'}
configs=[add('XCBuildConfiguration',name=name,buildSettings=settings) for name in ['Debug','Release']]
config=add('XCConfigurationList',buildConfigurations=configs,defaultConfigurationIsVisible=0,defaultConfigurationName='Debug')
target=add('PBXNativeTarget',name='FullAppHandoffUITests',productName='FullAppHandoffUITests',productReference=product,productType='com.apple.product-type.bundle.ui-testing',buildConfigurationList=config,buildPhases=[phase],buildRules=[],dependencies=[])
root=add('PBXProject',buildConfigurationList=config,compatibilityVersion='Xcode 14.0',developmentRegion='en',knownRegions=['en','Base'],mainGroup=group,productRefGroup=products,projectDirPath='',projectRoot='',targets=[target])
def pbx(v):
    if isinstance(v,dict): return '{\n'+'\n'.join(f'{json.dumps(k)} = {pbx(x)};' for k,x in v.items())+'\n}'
    if isinstance(v,list): return '('+','.join(pbx(x) for x in v)+')'
    return str(v) if isinstance(v,int) else json.dumps(v)
(project/'project.pbxproj').write_text('// !$*UTF8*$!\n'+pbx({'archiveVersion':1,'objectVersion':56,'objects':objects,'rootObject':root}))
scheme=project/'xcshareddata/xcschemes';scheme.mkdir(parents=True,exist_ok=True)
buildable=f'<BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target}" BuildableName="FullAppHandoffUITests.xctest" BlueprintName="FullAppHandoffUITests" ReferencedContainer="container:FullAppQA.xcodeproj"/>'
(scheme/'FullAppQA.xcscheme').write_text(f'''<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="2720" version="1.3"><BuildAction parallelizeBuildables="NO" buildImplicitDependencies="YES"><BuildActionEntries><BuildActionEntry buildForTesting="YES" buildForRunning="NO" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="YES">{buildable}</BuildActionEntry></BuildActionEntries></BuildAction><TestAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.IDEFoundation.Launcher.LLDB" shouldUseLaunchSchemeArgsEnv="NO"><Testables><TestableReference skipped="NO">{buildable}</TestableReference></Testables></TestAction></Scheme>''')
print(project)
