"""Prepare the Android launcher from the Miniquad source selected by Cargo."""
import json
from pathlib import Path
import re
import sys
from xml.etree import ElementTree as xml
from zipfile import ZIP_STORED, ZipFile


def config(metadata, compile_sdk):
    package = next(p for p in metadata['packages'] if p['id'] == metadata['resolve']['root'])
    android = package['metadata']['android']
    min_sdk = android['sdk']['min_sdk_version']
    target_sdk = android['sdk']['target_sdk_version']
    if not min_sdk <= target_sdk <= int(compile_sdk):
        raise ValueError(f'Invalid SDK selection: min {min_sdk}, target {target_sdk}, compile {compile_sdk}')
    return android, min_sdk, target_sdk


def prepare(metadata, out, compile_sdk):
    android, min_sdk, target_sdk = config(metadata, compile_sdk)
    ids = {p['id']: p for p in metadata['packages']}
    nodes = {n['id']: n for n in metadata['resolve']['nodes']}
    root = nodes[metadata['resolve']['root']]
    macroquad = next(d for d in root['dependencies'] if ids[d]['name'] == 'macroquad')
    mini = next(ids[d] for d in nodes[macroquad]['dependencies'] if ids[d]['name'] == 'miniquad')
    java = Path(mini['manifest_path']).parent / 'java'
    activity = (java / 'MainActivity.java').read_text(encoding='utf-8')
    activity = activity.replace('TARGET_PACKAGE_NAME', android['package']).replace('LIBRARY_NAME', 'opphilon')
    native = (java / 'QuadNative.java').read_text(encoding='utf-8')
    mobile_ui = (Path(__file__).parent / 'android' / 'MobileUi.java').read_text(
        encoding='utf-8').replace('TARGET_PACKAGE_NAME', android['package'])
    documents = (Path(__file__).parent / 'android' / 'MobileDocuments.java').read_text(
        encoding='utf-8').replace('TARGET_PACKAGE_NAME', android['package'])
    load = 'System.loadLibrary("opphilon");'
    declaration = 'public class QuadNative {'
    install = 'QuadNative.activityOnCreate(this);'
    if activity.count(load) != 1 or activity.count(install) != 1 or native.count(declaration) != 1:
        raise ValueError(f'Unexpected Miniquad Java template ({mini["version"]})')
    native = native.replace(declaration, declaration + '\n    public native static int init(Object context);')
    # Register callbacks and initialize the app context before creating the surface.
    init = 'view = new QuadSurface(this);'
    if activity.count(init) != 1:
        raise ValueError('Could not locate the Miniquad surface constructor')
    # Window-inset listeners need a live surface and must be in place before
    # setContentView attaches it and dispatches the initial window insets.
    activity = activity.replace(init, 'if (QuadNative.init(getApplicationContext()) != 0) {\n'
                                '            throw new IllegalStateException("Miniquad JNI initialization failed");\n'
                                '        }\n        ' + init + '\n        MobileUi.bind(this, view);')
    body_marker = '    //% MAIN_ACTIVITY_BODY'
    if activity.count(body_marker) != 1:
        raise ValueError('Could not locate the Miniquad Activity body marker')
    activity = activity.replace(body_marker, body_marker + '''
    public void mobileOpenInput(String title, String initial, int maxLength, boolean multiline) {
        MobileUi.openInput(title, initial, maxLength, multiline);
    }
    public int mobileTakeInputState() { return MobileUi.takeInputState(); }
    public long mobileSafeInsets() { return MobileUi.safeInsets(); }
    public String mobileTakeInputText() { return MobileUi.takeInputText(); }
    public boolean mobileInputOpen() { return MobileUi.isInputOpen(); }
    public void mobileCloseInput() { MobileUi.closeInput(); }
    public boolean mobilePickFiles(String folder, String extensions, boolean multi) {
        return MobileDocuments.open(this, folder, extensions, multi);
    }
    public String mobileTakeFiles() { return MobileDocuments.take(); }''')
    result_marker = '//% MAIN_ACTIVITY_ON_ACTIVITY_RESULT'
    if activity.count(result_marker) != 1:
        raise ValueError('Could not locate the Miniquad document result callback')
    activity = activity.replace(result_marker, '''if (!MobileDocuments.onResult(this, requestCode, resultCode, data)) {
            super.onActivityResult(requestCode, resultCode, data);
        }''')
    (out / 'MainActivity.java').write_text(activity, encoding='utf-8')
    (out / 'QuadNative.java').write_text(native, encoding='utf-8')
    (out / 'MobileUi.java').write_text(mobile_ui, encoding='utf-8')
    (out / 'MobileDocuments.java').write_text(documents, encoding='utf-8')

    namespace = 'http://schemas.android.com/apk/res/android'
    xml.register_namespace('android', namespace)

    def attrs(**values):
        return {f'{{{namespace}}}{k}': str(v) for k, v in values.items()}

    manifest = xml.Element('manifest', {'package': android['package'],
                           **attrs(versionCode=android['version_code'], versionName=ids[root['id']]['version'])})
    xml.SubElement(manifest, 'uses-sdk', attrs(minSdkVersion=min_sdk, targetSdkVersion=target_sdk))
    xml.SubElement(manifest, 'uses-permission', attrs(name='android.permission.INTERNET'))
    xml.SubElement(manifest, 'uses-feature', attrs(glEsVersion='0x00020000', required='true'))
    app = xml.SubElement(manifest, 'application', attrs(label=android['application']['label'],
                        theme='@android:style/Theme.Material.NoActionBar.Fullscreen', extractNativeLibs='true'))
    screen = xml.SubElement(app, 'activity', attrs(name='.MainActivity', exported='true',
                           screenOrientation='sensorLandscape', configChanges='orientation|screenSize|keyboardHidden'))
    launch = xml.SubElement(screen, 'intent-filter')
    xml.SubElement(launch, 'action', attrs(name='android.intent.action.MAIN'))
    xml.SubElement(launch, 'category', attrs(name='android.intent.category.LAUNCHER'))
    xml.ElementTree(manifest).write(out / 'AndroidManifest.xml', encoding='utf-8', xml_declaration=True)


def verify_jni(javap, bridge):
    """Compare the actual JVM descriptors to RegisterNatives before D8 runs."""
    declarations = re.findall(
        r'\bnative\s+\w+\s+(\w+)\([^)]*\);\s+descriptor:\s+(\S+)', javap
    )
    registrations = re.findall(r'method!\(\s*c"(\w+)"\s*,\s*c"([^"]+)"', bridge)
    expected = set(registrations) | {('init', '(Ljava/lang/Object;)I')}
    actual = set(declarations)
    if not registrations or actual != expected or len(actual) != len(declarations):
        raise ValueError(f'QuadNative JNI mismatch: missing in Java {sorted(expected - actual)}, '
                         f'unregistered Java declarations {sorted(actual - expected)}')
    print(f'Checked all {len(actual)} QuadNative method descriptors')


def main(args):
    cmd, *args = args
    if cmd == 'verify-jni':
        java, rust = args
        verify_jni(Path(java).read_text(encoding='utf-8-sig'), Path(rust).read_text(encoding='utf-8'))
    elif cmd == 'add':
        work, library, abi = args
        work, library = Path(work), Path(library)
        dex = sorted((work / 'dex').glob('classes*.dex'))
        if not (work / 'dex/classes.dex').is_file():
            raise ValueError('D8 did not produce classes.dex')
        with ZipFile(work / 'base.apk', 'a', compression=ZIP_STORED) as apk:
            for file in dex:
                apk.write(file, file.name)
            apk.write(library, f'lib/{abi}/libopphilon.so')
            apk.write('public/OFL-NotoSansSC.txt', 'assets/OFL-NotoSansSC.txt')
    else:
        path, *rest, compile_sdk = args
        metadata = json.loads(Path(path).read_text(encoding='utf-8-sig'))
        if cmd == 'min-sdk':
            _, min_sdk, _ = config(metadata, compile_sdk)
            print(min_sdk)
        elif cmd == 'prepare':
            prepare(metadata, Path(rest[0]), compile_sdk)
        else:
            raise ValueError(f'Unknown command {cmd}')


if __name__ == '__main__':
    main(sys.argv[1:])
