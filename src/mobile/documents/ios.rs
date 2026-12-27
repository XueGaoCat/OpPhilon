use super::{Selection,copy};
use dispatch2::DispatchQueue;
use objc2::{define_class,msg_send,MainThreadOnly,MainThreadMarker,DefinedClass,
    rc::Retained,runtime::ProtocolObject};
use objc2_foundation::{NSObject,NSObjectProtocol,NSArray,NSURL};
use objc2_ui_kit::{UIDocumentPickerDelegate,UIDocumentPickerViewController,UIApplication};
use objc2_uniform_type_identifiers::UTTypeData;
use std::{cell::RefCell,path::{Path,PathBuf},sync::{Mutex,mpsc::{self,Sender,Receiver,TryRecvError}}};

struct Request{
    folder:PathBuf,
    extensions:Vec<String>,
    sender:Sender<Selection>,
}

static REPLY:Mutex<Option<Receiver<Selection>>>=Mutex::new(None);

// UIKit holds the delegate weakly. Keep the reference on the main thread
// until the completion method has returned.
thread_local!{
    static CURRENT:RefCell<Option<Retained<FileDelegate>>>=const {RefCell::new(None)};
}
fn release_delegate(){
    DispatchQueue::main().exec_async(||{CURRENT.with(|c|c.borrow_mut().take());});
}

define_class!(
    // SAFETY: NSObject imposes no subclass requirements. UIKit calls this
    // delegate on the main thread and the selectors match its protocol.
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    #[name="OpPhilonFileDelegate"]
    #[ivars=Request]
    struct FileDelegate;

    unsafe impl NSObjectProtocol for FileDelegate {}
    unsafe impl UIDocumentPickerDelegate for FileDelegate{
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self,_picker:&UIDocumentPickerViewController,urls:&NSArray<NSURL>){
            let request=self.ivars();
            let sources=urls.iter().map(|url|url.path().map(|p|PathBuf::from(p.to_string())))
                .collect::<Option<Vec<_>>>();
            let folder=request.folder.clone();
            let extensions=request.extensions.clone();
            let tx=request.sender.clone();
            release_delegate();
            // asCopy gives us readable local URLs, even for iCloud providers.
            std::thread::spawn(move||{
                let allowed:Vec<_>=extensions.iter().map(String::as_str).collect();
                let result=sources.ok_or_else(||"未能读取文件地址".to_string())
                    .and_then(|files|copy::save(&folder,&allowed,&files));
                let _=tx.send(result);
            });
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self,_picker:&UIDocumentPickerViewController){
            let _=self.ivars().sender.send(Ok(vec![]));
            release_delegate();
        }
    }
);

#[allow(deprecated)]
fn present(request:Request,multi:bool){
    let Some(mtm)=MainThreadMarker::new()else{return;};
    let Some(root)=UIApplication::sharedApplication(mtm).keyWindow()
        .and_then(|w|w.rootViewController())else{return;};
    if root.presentedViewController().is_some(){
        let _=request.sender.send(Err("请先关闭正在显示的窗口".into()));
        return;
    }
    let allocated=FileDelegate::alloc(mtm).set_ivars(request);
    // SAFETY: NSObject's init is valid for the allocated subclass.
    let delegate:Retained<FileDelegate>=unsafe{msg_send![super(allocated),init]};
    // SAFETY: public.data is a non-null system constant on iOS 14 and later.
    // PEZ/RESPACK can have no registered type. Check extensions after selection.
    let types=NSArray::from_slice(&[unsafe{UTTypeData}]);
    let picker=UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
        UIDocumentPickerViewController::alloc(mtm),&types,true);
    picker.setAllowsMultipleSelection(multi);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    CURRENT.with(|c|*c.borrow_mut()=Some(delegate));
    root.presentViewController_animated_completion(&picker,true,None);
}

pub(crate) fn begin(folder:&Path,extensions:&[&str],multi:bool)->Result<(),String>{
    let mut reply=REPLY.lock().map_err(|_|"无法启动文件选择器")?;
    if reply.is_some(){return Err("已有文件选择器打开".into());}
    let (sender,rx)=mpsc::channel();
    *reply=Some(rx);
    let request=Request{folder:folder.into(),extensions:extensions.iter().map(|e|e.to_string()).collect(),sender};
    DispatchQueue::main().exec_async(move||present(request,multi));
    Ok(())
}

pub(crate) fn poll()->Option<Selection>{
    let mut reply=REPLY.lock().ok()?;
    let result=match reply.as_ref()?.try_recv(){
        Ok(result)=>result,
        Err(TryRecvError::Empty)=>return None,
        Err(TryRecvError::Disconnected)=>Err("未能打开系统文件选择器".into()),
    };
    *reply=None;
    Some(result)
}
